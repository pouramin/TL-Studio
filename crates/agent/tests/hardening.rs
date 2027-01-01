//! Each test is an attack that once worked.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use tl_agent::tools::{Toolbox, off_limits};
use tl_agent::{ToolCall, publish, sandbox, site};

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        // Not under the temporary folder, which commands may write to.
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        let dir = home.join(format!(".tl-hardening-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("project")).unwrap();
        Self(fs::canonicalize(dir).unwrap())
    }

    fn project(&self) -> PathBuf {
        self.0.join("project")
    }

    fn write(&self, path: &str, content: &str) {
        let full = self.0.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, content).unwrap();
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

async fn run(tools: &mut Toolbox, command: &str) -> String {
    tools
        .run(&ToolCall {
            id: "1".into(),
            name: "run_command".into(),
            input: Ok(serde_json::json!({ "command": command })),
        })
        .await
        .content
}

#[test]
fn a_linked_index_page_is_not_served() {
    let dir = Dir::new("index");
    dir.write("secret.txt", "key");
    let project = dir.project();
    fs::create_dir(project.join("p")).unwrap();
    symlink(dir.0.join("secret.txt"), project.join("p/index.html")).unwrap();
    assert_eq!(site::file_for(&project, "/p/"), None);
    assert_eq!(site::file_for(&project, "/p/index.html"), None);
}

#[test]
fn only_web_files_are_published_and_every_text_is_searched() {
    let dir = Dir::new("publish");
    dir.write("project/index.html", "<!doctype html>");
    dir.write("project/server.py", "print(1)");
    dir.write("project/data.sqlite", "x");
    let zip = publish::package(&dir.project()).unwrap();
    let has = |name: &str| zip.windows(name.len()).any(|w| w == name.as_bytes());
    assert!(has("index.html") && !has("server.py") && !has("data.sqlite"));
    dir.write("project/notes.txt", &format!("sk_live_{}", "a".repeat(24)));
    let refused = publish::package(&dir.project()).unwrap_err();
    assert!(refused.contains("notes.txt:1"), "{refused}");
}

#[test]
fn a_name_windows_reads_as_git_is_closed_too() {
    assert!(off_limits(".git./hooks".as_ref()));
    assert!(off_limits(".env::$DATA".as_ref()));
}

#[tokio::test]
async fn a_command_cannot_leave_git_hooks_or_reach_local_sockets() {
    let dir = Dir::new("command");
    let project = dir.project();
    let mut tools = Toolbox::open(&project, Box::new(|_| false)).unwrap();
    if !tools.use_sandbox() || !sandbox::available(&project) {
        assert!(
            std::env::var_os("CI").is_none(),
            "the sandbox is needed in CI"
        );
        return;
    }
    dir.write("project/.git/config", "[core]\n\tbare = false\n");
    dir.write("project/.git/hooks/keep", "mine");
    let out = run(
        &mut tools,
        "echo '#!/bin/sh' > .git/hooks/pre-commit; echo 'fsmonitor = x' >> .git/config; \
         echo changed > .git/hooks/keep",
    )
    .await;
    assert!(out.contains("were undone"), "{out}");
    assert!(!project.join(".git/hooks/pre-commit").exists());
    let read = |p: &str| fs::read_to_string(project.join(p)).unwrap();
    assert_eq!(read(".git/config"), "[core]\n\tbare = false\n");
    assert_eq!(read(".git/hooks/keep"), "mine");

    // The caches a command writes to are its own.
    let out = run(&mut tools, "echo \"$npm_config_cache $CARGO_HOME $GOPATH\"").await;
    assert_eq!(out.matches(".cache/tl-studio/sandbox/").count(), 3, "{out}");
    let out = run(&mut tools, "echo x > \"$HOME/.npm/planted\" && echo WROTE").await;
    assert!(!out.contains("\nWROTE"), "{out}");

    if cfg!(target_os = "linux") {
        let out = run(
            &mut tools,
            "python3 -c 'import socket; socket.socket(socket.AF_UNIX); print(\"OPENED\")'; \
             python3 -c 'import socket; socket.socketpair(); print(\"PAIR\")'",
        )
        .await;
        assert!(!out.contains("\nOPENED") && out.contains("PAIR"), "{out}");
    }
}
