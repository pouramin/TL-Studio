//! Undo restores everything, a failing check is never "done", and confined
//! commands stay inside.

use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use tl_agent::checkpoint::Checkpoints;
use tl_agent::checks::{self, Check};
use tl_agent::tools::Toolbox;
use tl_agent::{Conversation, End, Limits, Next, Reply, ToolCall, ToolOutput, Usage, run_checked};

/// A folder removed on drop.
struct Folder(PathBuf);

impl Folder {
    fn new(parent: PathBuf, name: &str, files: &[(&str, &str)]) -> Self {
        let dir = parent.join(format!("tl-safety-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for (path, content) in files {
            write(&dir, path, content);
        }
        Self(dir)
    }

    fn temp(name: &str, files: &[(&str, &str)]) -> Self {
        Self::new(std::env::temp_dir(), name, files)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write(root: &Path, path: &str, content: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// Every file and folder with its content.
fn everything(root: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    let mut all = BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for item in fs::read_dir(folder).unwrap() {
            let path = item.unwrap().path();
            let name = path.strip_prefix(root).unwrap().to_string_lossy().into();
            if path.is_dir() {
                folders.push(path);
                all.insert(name, None);
            } else {
                all.insert(name, Some(fs::read(path).unwrap()));
            }
        }
    }
    all
}

#[test]
fn undo_brings_the_whole_project_back_and_redo_returns() {
    let project = Folder::temp(
        "undo",
        &[
            ("src/a.txt", "one"),
            ("src/deep/b.txt", "two"),
            (".env", "SECRET=1"),
            ("node_modules/x/index.js", "installed"),
        ],
    );
    let data = Folder::temp("undo-data", &[]);
    let checkpoints = Checkpoints::new(&project.0, &data.0).unwrap();
    let before = everything(&project.0);
    checkpoints.take().unwrap();

    // Everything a task can do: change, delete, add, turn a file into a folder.
    write(&project.0, "src/a.txt", "changed");
    write(&project.0, ".env", "SECRET=2");
    fs::remove_dir_all(project.0.join("src/deep")).unwrap();
    write(&project.0, "src/deep", "now a file");
    write(&project.0, "new/folder/c.txt", "new");
    let after = everything(&project.0);

    checkpoints.undo().unwrap();
    assert_eq!(everything(&project.0), before);
    checkpoints.redo().unwrap();
    assert_eq!(everything(&project.0), after);
}

#[cfg(unix)]
#[test]
fn undo_restores_modes_and_links_and_cannot_be_kept_inside_the_project() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let project = Folder::temp("modes", &[("run.sh", "echo")]);
    let data = Folder::temp("modes-data", &[]);
    let script = project.0.join("run.sh");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    symlink("run.sh", project.0.join("link")).unwrap();
    assert!(Checkpoints::new(&project.0, &project.0.join("data")).is_err());
    symlink(&project.0, data.0.join("way-in")).unwrap();
    assert!(Checkpoints::new(&project.0, &data.0.join("way-in/data")).is_err());

    let checkpoints = Checkpoints::new(&project.0, &data.0).unwrap();
    checkpoints.take().unwrap();
    fs::remove_file(&script).unwrap();
    fs::remove_file(project.0.join("link")).unwrap();
    checkpoints.undo().unwrap();

    assert_eq!(
        fs::metadata(&script).unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert_eq!(
        fs::read_link(project.0.join("link")).unwrap(),
        Path::new("run.sh")
    );
}

/// A model that does as it is told: each reply is a file to write, or "done".
struct Script {
    replies: VecDeque<Option<(&'static str, &'static str)>>,
    told: Vec<String>,
}

impl Script {
    fn new(replies: &[Option<(&'static str, &'static str)>]) -> Self {
        Self {
            replies: replies.iter().copied().collect(),
            told: Vec::new(),
        }
    }
}

impl Conversation for Script {
    async fn send(&mut self, _: &mut dyn FnMut(&str)) -> Result<Reply, String> {
        let next = match self.replies.pop_front().flatten() {
            Some((path, content)) => Next::Tools(vec![ToolCall {
                id: "1".into(),
                name: "write_file".into(),
                input: Ok(json!({"path": path, "content": content})),
            }]),
            None => Next::Done,
        };
        Ok(Reply {
            model: None,
            cost: None,
            text: String::new(),
            next,
            usage: Usage::default(),
        })
    }

    fn add_user(&mut self, text: &str) {
        self.told.push(text.into());
    }

    fn history(&self) -> Result<Value, String> {
        Ok(Value::Null)
    }

    fn push_results(&mut self, _: Vec<ToolOutput>) {}
}

/// Passes once `fixed` exists.
fn needs_fix() -> Check {
    let command = if cfg!(windows) {
        "if not exist fixed (echo missing fixed && exit 1)"
    } else {
        "test -f fixed || { echo missing fixed; exit 1; }"
    };
    Check::new("", command)
}

async fn work(name: &str, script: &mut Script) -> End {
    let project = Folder::temp(name, &[("a.txt", "a")]);
    let mut tools = Toolbox::open(&project.0, Box::new(|_| true)).unwrap();
    tools.set_checks(vec![needs_fix()]);
    let mut changed = || project.0.join("a.txt").exists() && everything(&project.0).len() > 3;
    run_checked(script, &mut tools, Limits::default(), &mut changed, |_| {})
        .await
        .unwrap()
        .end
}

#[tokio::test]
async fn a_failing_check_sends_the_model_back_until_it_passes() {
    let mut script = Script::new(&[Some(("b.txt", "b")), None, Some(("fixed", "")), None]);
    assert_eq!(work("gate-fix", &mut script).await, End::Done);
    assert_eq!(script.told.len(), 1);
    assert!(
        script.told[0].contains("missing fixed"),
        "{}",
        script.told[0]
    );
}

#[tokio::test]
async fn a_check_that_keeps_failing_is_never_done() {
    let mut script = Script::new(&[Some(("b.txt", "b"))]);
    let End::Stopped(why) = work("gate-stuck", &mut script).await else {
        panic!("a broken project was called done");
    };
    assert!(why.starts_with("still failing"), "{why}");
    assert_eq!(script.told.len(), 3);
}

#[tokio::test]
async fn a_check_the_person_refuses_leaves_the_task_unverified() {
    let project = Folder::temp("gate-refused", &[]);
    let mut tools = Toolbox::open(&project.0, Box::new(|_| false)).unwrap();
    tools.set_checks(vec![needs_fix()]);
    let mut script = Script::new(&[Some(("b.txt", "b"))]);
    let end = run_checked(
        &mut script,
        &mut tools,
        Limits::default(),
        &mut || true,
        |_| {},
    )
    .await
    .unwrap()
    .end;
    assert!(matches!(end, End::Stopped(why) if why.starts_with("changed but not verified")));
}

#[test]
fn checks_come_from_the_project_files() {
    let project = Folder::temp(
        "detect",
        &[
            (
                "web/package.json",
                r#"{"scripts": {"build": "vite build", "test": "echo \"Error: no test specified\""}}"#,
            ),
            ("web/pnpm-lock.yaml", ""),
            ("api/go.mod", "module api"),
        ],
    );
    let found: Vec<String> = checks::detect(&project.0)
        .iter()
        .map(Check::label)
        .collect();
    assert_eq!(
        found,
        [
            "api: go vet ./...",
            "api: go test ./...",
            "web: pnpm run build"
        ]
    );
}

/// Commands are confined on Linux (6.7 or newer) and macOS.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[tokio::test]
async fn confined_commands_stay_in_the_project() {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    // Outside the project, and not in a temporary folder.
    let outside = Folder::new(home, "outside", &[("secret.txt", "hidden")]);
    let project = Folder::temp("sandbox", &[]);
    let listener = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut tools = Toolbox::open(&project.0, Box::new(|_| false)).unwrap();
    assert!(tools.use_sandbox(), "this system should offer a sandbox");

    let run = async |tools: &mut Toolbox, command: String| {
        let call = ToolCall {
            id: "1".into(),
            name: "run_command".into(),
            input: Ok(json!({"command": command})),
        };
        tools.run(&call).await.content
    };

    let out = run(&mut tools, "echo ok > inside && cat inside".into()).await;
    assert!(out.contains("ok"), "{out}");
    let secret = outside.0.join("secret.txt");
    let out = run(&mut tools, format!("cat '{}'", secret.display())).await;
    assert!(!out.contains("hidden"), "{out}");
    run(&mut tools, format!("echo no > '{}'", secret.display())).await;
    assert_eq!(fs::read_to_string(&secret).unwrap(), "hidden");
    // Network needs the person, who says no here.
    let call = ToolCall {
        id: "1".into(),
        name: "run_command".into(),
        input: Ok(json!({"command": "true", "network": true})),
    };
    assert!(tools.run(&call).await.is_error);
    // This process is not confined.
    assert_eq!(fs::read_to_string(&secret).unwrap(), "hidden");
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_ok());
}
