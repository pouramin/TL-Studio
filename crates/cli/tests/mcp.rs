use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn mcp_session_over_stdio() {
    let dir = std::env::temp_dir().join(format!("tl-mcp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.py"), "def target():\n    pass\n\ntarget()\n").unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_tls"))
        .args(["--root", dir.to_str().unwrap(), "mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let requests = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"callers","arguments":{"name":"target"}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"find_symbol","arguments":{}}}"#,
        "not json",
    ];
    let mut stdin = child.stdin.take().unwrap();
    for r in requests {
        writeln!(stdin, "{r}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();

    let replies: Vec<serde_json::Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(replies.len(), 5, "the notification gets no reply");
    assert_eq!(replies[1]["result"]["tools"].as_array().unwrap().len(), 3);
    let text = replies[2]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("a.py:4 in <top level>: target()"), "{text}");
    assert_eq!(replies[3]["result"]["isError"], true);
    assert_eq!(replies[4]["error"]["code"], -32700);
}

/// Replies to one `edit_lines` call, and the file afterwards.
fn edit(dir: &std::path::Path, flags: &[&str]) -> (serde_json::Value, String) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("a.py"), "target(1)\n").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_tls"))
        .args(["--root", dir.to_str().unwrap(), "mcp"])
        .args(flags)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let request = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"edit_lines","arguments":{"edits":[{"path":"a.py","line":1,"old":"1","new":"2"}]}}}"#;
    writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
    let out = child.wait_with_output().unwrap();
    let file = std::fs::read_to_string(dir.join("a.py")).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    (serde_json::from_slice(&out.stdout).unwrap(), file)
}

#[test]
fn editing_over_mcp_needs_the_flag() {
    let dir = std::env::temp_dir().join(format!("tl-mcp-edit-{}", std::process::id()));
    let (refused, file) = edit(&dir, &[]);
    assert_eq!(refused["result"]["isError"], true);
    assert_eq!(file, "target(1)\n");
    let (done, file) = edit(&dir, &["--edits"]);
    assert_eq!(done["result"]["isError"], false, "{done}");
    assert_eq!(file, "target(2)\n");
}
