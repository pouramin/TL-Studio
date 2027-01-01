//! The commands around the agent, against a local server.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;

fn tls(dir: &Path, args: &[&str]) -> Output {
    let project = dir.join("project");
    std::fs::create_dir_all(&project).unwrap();
    Command::new(env!("CARGO_BIN_EXE_tls"))
        .arg("--root")
        .arg(project)
        .args(args)
        .env("TL_CONFIG_DIR", dir.join("config"))
        .env("TL_NO_KEYCHAIN", "1")
        .env("NO_PROXY", "127.0.0.1")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn connect_run_and_continue() {
    let dir = std::env::temp_dir().join(format!("tl-cli-agent-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (sent, received) = mpsc::channel();
    std::thread::spawn(move || {
        // The first task writes a file and then answers; the second only answers.
        let call = "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c\",\"function\":{\"name\":\"write_file\",\"arguments\":\"{\\\"path\\\":\\\"made.txt\\\",\\\"content\\\":\\\"x\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\ndata: [DONE]\n\n";
        let answer = "data: {\"choices\":[{\"delta\":{\"content\":\"Hi.\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
        for (reply, socket) in [call, answer, answer].into_iter().zip(listener.incoming()) {
            let mut socket = socket.unwrap();
            let mut request = Vec::new();
            let mut chunk = [0; 4096];
            loop {
                let n = socket.read(&mut chunk).unwrap();
                request.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&request).to_string();
                // The body is one JSON object; it is whole once it parses.
                if let Some((_, body)) = text.split_once("\r\n\r\n")
                    && let Ok(body) = serde_json::from_str::<serde_json::Value>(body)
                {
                    sent.send(body).unwrap();
                    break;
                }
                assert!(n > 0, "the request ended early");
            }
            write!(
                socket,
                "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                reply.len()
            )
            .unwrap();
        }
    });

    // Ollama needs no key, so connecting asks no server.
    let connected = tls(&dir, &["connect", "ollama", "--model", "m"]);
    assert!(connected.status.success(), "{connected:?}");

    let first = tls(&dir, &["run", "--base-url", &url, "one"]);
    assert!(first.status.success(), "{first:?}");
    assert_eq!(String::from_utf8_lossy(&first.stdout), "Hi.\n");
    let made = dir.join("project").join("made.txt");
    assert!(made.is_file());
    let second = tls(&dir, &["run", "--continue", "--base-url", &url, "two"]);
    assert!(second.status.success(), "{second:?}");
    // The second task changed nothing, so undo takes back the first.
    assert!(tls(&dir, &["undo"]).status.success());
    assert!(!made.exists());
    assert!(tls(&dir, &["redo"]).status.success());
    assert!(made.is_file());

    let requests: Vec<_> = received.iter().collect();
    assert_eq!(requests[0]["model"], "m");
    assert_eq!(requests[2]["messages"].as_array().unwrap().len(), 6);

    let other = tls(
        &dir,
        &[
            "run",
            "--continue",
            "--provider",
            "openai",
            "--base-url",
            &url,
            "x",
        ],
    );
    assert!(
        !other.status.success(),
        "a history cannot move to another provider"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
