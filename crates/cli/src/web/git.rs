//! The person's Git, run in the project for the panel: what changed, and
//! committing, branching and exchanging it.

use super::files;
use serde_json::{Value, json};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tl_agent::tools::{off_limits, plain};

const LOCAL: Duration = Duration::from_secs(30);
const NETWORK: Duration = Duration::from_secs(180);
const MAX_OUTPUT: u64 = 1024 * 1024;
const MAX_FILES: usize = 2000;

struct Ran {
    ok: bool,
    out: String,
    err: String,
}

fn run(root: &Path, args: &[&str], limit: Duration) -> Result<Ran, String> {
    let mut command = Command::new("git");
    command
        .current_dir(plain(root))
        // Nothing of a project's settings is run just by looking at it.
        .args(["-c", "core.fsmonitor=false", "-c", "core.quotepath=false"])
        .args(args)
        // A password is asked for by the system's own window, or not at all:
        // there is no terminal to type it in here.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, tl_agent::tools::NO_WINDOW);
    let mut child = command.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "Git is not installed".to_string(),
        _ => format!("git: {e}"),
    })?;
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut text = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = (&mut pipe).take(MAX_OUTPUT).read_to_end(&mut text);
                // Drained, so a long output does not leave Git waiting.
                let _ = std::io::copy(&mut pipe, &mut std::io::sink());
            }
            String::from_utf8_lossy(&text).into_owned()
        })
    };
    let out = read(child.stdout.take().map(|p| Box::new(p) as _));
    let err = read(child.stderr.take().map(|p| Box::new(p) as _));
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| format!("git: {e}"))? {
            break status;
        }
        if started.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Git took too long".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    Ok(Ran {
        ok: status.success(),
        out: out.join().unwrap_or_default(),
        err: err.join().unwrap_or_default(),
    })
}

fn must(root: &Path, args: &[&str], limit: Duration) -> Result<String, String> {
    let ran = run(root, args, limit)?;
    if ran.ok {
        return Ok(ran.out);
    }
    let said = if ran.err.trim().is_empty() {
        ran.out
    } else {
        ran.err
    };
    Err(said.trim().chars().take(600).collect())
}

/// Whether the project itself is a repository, not merely inside one: a
/// commit there would take in files from outside the project.
fn is_repository(root: &Path) -> Result<bool, String> {
    let ran = run(root, &["rev-parse", "--show-prefix"], LOCAL)?;
    Ok(ran.ok && ran.out.trim().is_empty())
}

pub fn status(root: &Path) -> Result<Value, String> {
    if let Err(why) = run(root, &["--version"], LOCAL) {
        return Ok(json!({"missing": why}));
    }
    if !is_repository(root)? {
        return Ok(json!({"repository": false}));
    }
    let out = must(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--branch",
            "--untracked-files=all",
        ],
        LOCAL,
    )?;
    let mut entries = out.split('\0');
    let mut branch = String::new();
    let mut files = Vec::new();
    while let Some(entry) = entries.next() {
        if let Some(head) = entry.strip_prefix("## ") {
            branch = head.to_string();
            continue;
        }
        let (Some(code), Some(path)) = (entry.get(..2), entry.get(3..)) else {
            continue;
        };
        // A rename is followed by the old name.
        let from = code.contains(['R', 'C']).then(|| entries.next()).flatten();
        if files.len() < MAX_FILES {
            let mut code = code.chars();
            let (index, work) = (code.next().unwrap_or(' '), code.next().unwrap_or(' '));
            let conflict =
                index == 'U' || work == 'U' || (index == work && matches!(index, 'A' | 'D'));
            files.push(
                json!({"path": path, "from": from, "index": index.to_string(),
                "work": work.to_string(), "conflict": conflict,
                "secret": off_limits(Path::new(path))}),
            );
        }
    }
    let log = run(
        root,
        &["log", "-30", "--pretty=format:%h%x09%an%x09%ar%x09%s"],
        LOCAL,
    )?;
    let log: Vec<Value> = log
        .out
        .lines()
        .filter(|_| log.ok)
        .filter_map(|line| {
            let mut parts = line.splitn(4, '\t');
            Some(json!({"id": parts.next()?, "author": parts.next()?,
                        "when": parts.next()?, "subject": parts.next()?}))
        })
        .collect();
    let branches: Vec<String> = must(root, &["branch", "--format=%(refname:short)"], LOCAL)?
        .lines()
        .map(str::to_string)
        .collect();
    let current = run(root, &["symbolic-ref", "--short", "HEAD"], LOCAL)?;
    let remote = !must(root, &["remote"], LOCAL)?.trim().is_empty();
    let merging = run(root, &["rev-parse", "--verify", "-q", "MERGE_HEAD"], LOCAL)?.ok;
    Ok(json!({
        "merging": merging,
        "repository": true,
        "branch": if current.ok { current.out.trim() } else { "" },
        "tracking": branch,
        "branches": branches,
        "remote": remote,
        "files": files,
        "log": log,
    }))
}

fn has_commits(root: &Path) -> Result<bool, String> {
    Ok(run(root, &["rev-parse", "--verify", "-q", "HEAD"], LOCAL)?.ok)
}

/// One of the panel's buttons.
pub fn act(root: &Path, action: &str, body: &Value) -> Result<Value, String> {
    let text = |key: &str| body[key].as_str().unwrap_or_default().trim().to_string();
    let paths: Vec<&str> = body["paths"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    for path in &paths {
        files::inside(root, path)?;
    }
    let with_paths = |first: &[&str]| -> Result<String, String> {
        if paths.is_empty() {
            return Err("choose a file".into());
        }
        let mut args = first.to_vec();
        args.push("--");
        args.extend(&paths);
        must(root, &args, LOCAL)
    };
    if action == "init" {
        must(root, &["init"], LOCAL)?;
        let ignore = root.join(".gitignore");
        // So secrets and installed packages are not committed by accident.
        if !ignore.exists() {
            let _ = std::fs::write(
                ignore,
                ".env\n.env.*\n!.env.example\n*.key\n*.pem\nnode_modules/\ntarget/\n__pycache__/\n.tlstudio/\n",
            );
        }
        return Ok(json!({}));
    }
    if !is_repository(root)? {
        return Err("this project is not a Git repository".into());
    }
    let branch = || -> Result<String, String> {
        let name = text("branch");
        if name.is_empty() || name.starts_with('-') {
            return Err("not a branch name".into());
        }
        Ok(name)
    };
    let said = match action {
        "diff" => {
            let mut args = vec!["diff", "--no-color", "--no-ext-diff", "--no-textconv"];
            if body["staged"] == true {
                args.push("--cached");
            }
            if body["untracked"] == true {
                let path = paths.first().ok_or("choose a file")?;
                let content = std::fs::read_to_string(files::inside(root, path)?)
                    .unwrap_or_else(|_| "(not a text file)".into());
                let lines: Vec<String> = content.lines().map(|l| format!("+{l}")).collect();
                return Ok(json!({"diff": lines.join("\n")}));
            }
            return Ok(json!({"diff": with_paths(&args)?}));
        }
        "show" => {
            let id = text("id");
            if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err("not a commit".into());
            }
            let args = ["show", "--no-color", "--no-ext-diff", "--no-textconv", &id];
            return Ok(json!({"diff": must(root, &args, LOCAL)?}));
        }
        "stage" => with_paths(&["add", "-A"])?,
        "unstage" if has_commits(root)? => with_paths(&["reset", "-q"])?,
        "unstage" => with_paths(&["rm", "--cached", "-r", "-q"])?,
        "discard" => {
            let path = paths.first().ok_or("choose a file")?;
            if body["untracked"] == true {
                files::delete(root, path)?;
                String::new()
            } else {
                with_paths(&["checkout", "-q"])?
            }
        }
        "commit" => {
            let message = text("message");
            if message.is_empty() {
                return Err("write what this change is".into());
            }
            let ran = run(root, &["commit", "-m", &message], LOCAL)?;
            if !ran.ok && ran.err.contains("tell me who you are") {
                return Ok(json!({"identity": true}));
            }
            if !ran.ok {
                let said = if ran.err.trim().is_empty() {
                    ran.out
                } else {
                    ran.err
                };
                return Err(said.trim().chars().take(600).collect());
            }
            ran.out
        }
        "identity" => {
            let (name, email) = (text("name"), text("email"));
            if name.is_empty() || email.is_empty() {
                return Err("both a name and an email are needed".into());
            }
            must(root, &["config", "user.name", &name], LOCAL)?;
            must(root, &["config", "user.email", &email], LOCAL)?
        }
        "switch" => must(root, &["checkout", "-q", &branch()?, "--"], LOCAL)?,
        "branch" => must(root, &["checkout", "-q", "-b", &branch()?], LOCAL)?,
        "fetch" => must(root, &["fetch"], NETWORK)?,
        "pull" => {
            let ran = run(root, &["pull", "--ff-only"], NETWORK)?;
            if !ran.ok && ran.err.contains("fast-forward") {
                // Both sides have new commits: the page asks before merging.
                return Ok(json!({"diverged": true}));
            }
            if !ran.ok {
                return Err(ran.err.trim().chars().take(600).collect());
            }
            ran.out
        }
        "merge" => {
            let ran = run(root, &["pull", "--no-rebase", "--no-edit"], NETWORK)?;
            // A conflict is not a failure: the panel shows what to decide.
            if !ran.ok && !ran.out.contains("CONFLICT") {
                return Err(ran.err.trim().chars().take(600).collect());
            }
            ran.out
        }
        "resolve" => {
            let side = match text("side").as_str() {
                "mine" => "--ours",
                "theirs" => "--theirs",
                // Edited by hand or by the agent.
                "done" => "",
                _ => return Err("choose a side".into()),
            };
            if side.is_empty() {
                for path in &paths {
                    let content =
                        std::fs::read_to_string(files::inside(root, path)?).unwrap_or_default();
                    if content.lines().any(|l| l.starts_with("<<<<<<< ")) {
                        return Err(format!("{path} still has conflict marks"));
                    }
                }
            } else if with_paths(&["checkout", side]).is_err() {
                // That side removed the file.
                with_paths(&["rm", "-q"])?;
                return Ok(json!({}));
            }
            with_paths(&["add", "-A"])?
        }
        "merge_abort" => must(root, &["merge", "--abort"], LOCAL)?,
        "push" => {
            let has_upstream = run(root, &["rev-parse", "--abbrev-ref", "@{u}"], LOCAL)?.ok;
            if has_upstream {
                must(root, &["push"], NETWORK)?
            } else {
                must(root, &["push", "-u", "origin", "HEAD"], NETWORK)?
            }
        }
        _ => return Err("unknown request".into()),
    };
    Ok(json!({"said": said.trim()}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn changes_are_listed_committed_and_taken_back() {
        let root = std::env::temp_dir().join(format!("tl-git-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        if status(&root).unwrap()["missing"].is_string() {
            return;
        }
        assert_eq!(status(&root).unwrap()["repository"], false);
        act(&root, "init", &json!({})).unwrap();
        fs::write(root.join("a.txt"), "one\n").unwrap();
        let new = status(&root).unwrap();
        let listed: Vec<&str> = new["files"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|f| f["path"].as_str())
            .collect();
        assert_eq!(listed, [".gitignore", "a.txt"]);
        let both = json!({"paths": ["a.txt", ".gitignore"]});
        act(&root, "stage", &both).unwrap();
        act(&root, "unstage", &both).unwrap();
        act(&root, "stage", &both).unwrap();
        let who = json!({"name": "T", "email": "t@example.invalid"});
        act(&root, "identity", &who).unwrap();
        act(&root, "commit", &json!({"message": "first"})).unwrap();
        fs::write(root.join("a.txt"), "two\n").unwrap();
        let diff = act(&root, "diff", &json!({"paths": ["a.txt"]})).unwrap();
        assert!(diff["diff"].as_str().unwrap().contains("+two"));
        act(&root, "discard", &json!({"paths": ["a.txt"]})).unwrap();
        assert_eq!(
            fs::read_to_string(root.join("a.txt")).unwrap().trim(),
            "one"
        );
        act(&root, "branch", &json!({"branch": "work"})).unwrap();
        let now = status(&root).unwrap();
        assert_eq!(now["branch"], "work");
        assert_eq!(now["log"][0]["subject"], "first");
        assert!(act(&root, "switch", &json!({"branch": "-f"})).is_err());
        assert!(act(&root, "stage", &json!({"paths": ["../x"]})).is_err());
        fs::remove_dir_all(&root).unwrap();
    }
}
