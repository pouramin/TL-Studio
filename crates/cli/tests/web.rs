//! `tls web`, driven over HTTP the way the page drives it, with a scripted
//! model behind it.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn call_tool(name: &str, arguments: Value) -> Value {
    json!({"tool_calls": [{"index": 0, "id": "c1",
        "function": {"name": name, "arguments": arguments.to_string()}}]})
}

/// Answers each request with the next of `replies`.
fn model(replies: Vec<Value>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for (delta, stream) in replies.into_iter().zip(listener.incoming()) {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
                if line == "\r\n" || line.is_empty() {
                    break;
                }
            }
            reader.read_exact(&mut vec![0; length]).unwrap();
            let reason = if delta.get("tool_calls").is_some() {
                "tool_calls"
            } else {
                "stop"
            };
            let body = format!(
                "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
                json!({"choices": [{"delta": delta}]}),
                json!({"choices": [{"delta": {}, "finish_reason": reason}]})
            );
            write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\
                 content-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    url
}

struct Web {
    child: Child,
    address: String,
    token: String,
    dir: PathBuf,
}

impl Drop for Web {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Status and body of one request.
fn http(address: &str, method: &str, path: &str, headers: &str, body: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(address).unwrap();
    let host = if headers.contains("Host:") {
        String::new()
    } else {
        format!("Host: {address}\r\n")
    };
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\n{host}{headers}Content-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let status = answer.split(' ').nth(1).unwrap().parse().unwrap();
    let body = answer.split_once("\r\n\r\n").map_or("", |(_, b)| b);
    (status, body.to_string())
}

impl Web {
    fn start(name: &str, replies: Vec<Value>) -> Self {
        let dir = std::env::temp_dir().join(format!("tl-web-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let project = dir.join("project");
        std::fs::create_dir_all(&project).unwrap();
        let url = model(replies);
        let mut child = Command::new(env!("CARGO_BIN_EXE_tls"))
            .args(["--root", project.to_str().unwrap(), "web", "--no-open"])
            .args([
                "--provider",
                "ollama",
                "--model",
                "fake",
                "--base-url",
                &url,
            ])
            .env("TL_CONFIG_DIR", dir.join("config"))
            .env("TL_NO_KEYCHAIN", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut first = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut first)
            .unwrap();
        let (address, token) = first
            .trim()
            .strip_prefix("TL Studio: http://")
            .and_then(|rest| rest.split_once("/#"))
            .unwrap_or_else(|| panic!("no address in {first:?}"));
        Self {
            child,
            address: address.to_string(),
            token: token.to_string(),
            dir,
        }
    }

    fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let headers = format!("X-TL-Token: {}\r\n", self.token);
        let (status, body) = http(&self.address, "POST", path, &headers, &body.to_string());
        (status, serde_json::from_str(&body).unwrap_or(Value::Null))
    }

    /// Follows the events until `wanted` is satisfied by what has been seen.
    fn until(&self, wanted: impl Fn(&[Value], &Value) -> bool) -> (Vec<Value>, Value) {
        let started = Instant::now();
        let mut seen = Vec::new();
        let mut next = json!({"epoch": 0, "after": 0, "version": 0, "ask": 0});
        while started.elapsed() < Duration::from_secs(60) {
            let (status, news) = self.post("/api/events", next.clone());
            assert_eq!(status, 200);
            seen.extend(news["events"].as_array().unwrap().iter().cloned());
            if wanted(&seen, &news) {
                return (seen, news);
            }
            next = json!({"epoch": news["epoch"], "version": news["version"],
                "after": seen.len(), "ask": news["ask"]["id"].as_u64().unwrap_or(0)});
        }
        panic!("gave up waiting; saw {seen:#?}");
    }

    fn finished(&self, tasks: usize) -> Vec<Value> {
        let ends = move |seen: &[Value]| seen.iter().filter(|e| e["t"] == "end").count();
        self.until(|seen, news| ends(seen) == tasks && news["busy"] == false)
            .0
    }
}

/// Passes the browser check, which runs where there is a browser.
const PAGE: &str = "<!doctype html><html lang=\"en\"><head><meta name=\"viewport\" \
    content=\"width=device-width\"><title>t</title></head><body><h1>hi</h1></body></html>\n";

#[test]
fn only_the_holder_of_the_token_is_served() {
    let web = Web::start("guard", Vec::new());
    let token = format!("X-TL-Token: {}\r\n", web.token);
    let status =
        |method: &str, path: &str, headers: &str| http(&web.address, method, path, headers, "{}").0;
    assert_eq!(status("GET", "/", ""), 200);
    assert_eq!(status("POST", "/api/info", ""), 403);
    assert_eq!(status("POST", "/api/info", "X-TL-Token: guess\r\n"), 403);
    assert_eq!(status("POST", "/api/info", &token), 200);
    // A name pointed at this machine by someone else's site.
    let foreign = format!("Host: evil.example\r\n{token}");
    assert_eq!(status("POST", "/api/info", &foreign), 403);
    assert_eq!(status("GET", "/", "Host: evil.example\r\n"), 403);
    assert_eq!(status("GET", "/../store.rs", ""), 404);
}

#[test]
fn a_task_is_run_shown_previewed_and_taken_back() {
    let web = Web::start(
        "task",
        vec![
            call_tool("write_file", json!({"path": "index.html", "content": PAGE})),
            json!({"content": "Made it."}),
        ],
    );
    let (status, _) = web.post("/api/task", json!({"text": "make a page"}));
    assert_eq!(status, 200);
    let events = web.finished(1);
    let of = |kind: &str| events.iter().find(|e| e["t"] == kind).unwrap();
    assert_eq!(of("user")["text"], "make a page");
    assert_eq!(of("tool")["detail"], "index.html");
    assert_eq!(of("changes")["files"][0]["kind"], "added");
    let diff = of("changes")["files"][0]["diff"].as_str().unwrap();
    assert!(diff.contains("<h1>hi</h1>"), "{diff}");
    assert_eq!(of("end")["ok"], true, "{events:#?}");

    let info = web.post("/api/info", json!({})).1;
    assert_eq!(info["hasPage"], true);
    assert_eq!(info["canUndo"], true);
    let preview = info["previewUrl"].as_str().unwrap();
    let preview = preview.trim_start_matches("http://").trim_end_matches('/');
    assert_ne!(preview, web.address, "the preview is its own origin");
    // The preview adds the script that reports what the page prints.
    let page = http(preview, "GET", "/", "", "");
    let added = "<script src=\"/__tl_console.js\"></script>";
    assert!(page.1.contains(added), "{}", page.1);
    assert_eq!((page.0, page.1.replace(added, "")), (200, PAGE.to_string()));

    // The editor reads and saves the same file, and stays in the project.
    let read = web.post("/api/read", json!({"path": "index.html"})).1;
    assert_eq!(read["content"], PAGE);
    let save = json!({"path": "index.html", "content": PAGE, "mark": read["mark"]});
    assert_eq!(web.post("/api/write", save).0, 200);
    let listed = web.post("/api/files", json!({})).1;
    assert_eq!(listed["files"][0]["path"], "index.html", "{listed}");
    let outside = web.post("/api/read", json!({"path": "../../etc/passwd"}));
    assert_eq!(outside.0, 400);
    let checked = web.post(
        "/api/check",
        json!({"path": "a.js", "content": "const x = ;"}),
    );
    assert_eq!(checked.1["errors"][0]["line"], 1, "{}", checked.1);
    assert_eq!(http(preview, "GET", "/.tlstudio/chat.json", "", "").0, 404);

    assert_eq!(web.post("/api/undo", json!({})).0, 200);
    assert_eq!(http(preview, "GET", "/", "", "").0, 404);
    assert_eq!(web.post("/api/redo", json!({})).0, 200);
    assert_eq!(http(preview, "GET", "/", "", "").0, 200);
}

#[test]
fn the_editor_knows_the_project_without_a_language_server() {
    // PHP has no server here, so the answers come from the program's index.
    let web = Web::start("intel", vec![]);
    let write = |path: &str, content: &str| {
        let saved = web.post("/api/write", json!({"path": path, "content": content}));
        assert_eq!(saved.0, 200, "{}", saved.1);
    };
    write(
        "lib.php",
        "<?php\nfunction add_numbers($a, $b) { return $a + $b; }\n",
    );
    write("main.php", "<?php\nadd_");
    let at = |word: &str| {
        json!({"path": "main.php", "content": "<?php\nadd_",
                                "line": 1, "column": 4, "word": word})
    };
    let offered = web.post("/api/intel/complete", at("add_")).1;
    assert_eq!(offered["items"][0]["label"], "add_numbers", "{offered}");
    let places = web.post("/api/intel/definition", at("add_numbers")).1;
    assert_eq!(places["places"][0]["path"], "lib.php", "{places}");
    assert_eq!(places["places"][0]["line"], 2);
    let told = web.post("/api/intel/hover", at("add_numbers")).1;
    assert!(
        told["text"]
            .as_str()
            .unwrap()
            .contains("function add_numbers")
    );

    let found = web.post("/api/search", json!({"query": "add_numbers"})).1;
    assert_eq!(found["found"][0]["path"], "lib.php", "{found}");
    let change = json!({"query": "add_numbers", "with": "sum", "paths": ["lib.php"]});
    assert_eq!(web.post("/api/replace", change).1["count"], 1);
    assert_eq!(web.post("/api/undo", json!({})).0, 200);
    let read = web.post("/api/read", json!({"path": "lib.php"})).1;
    assert!(read["content"].as_str().unwrap().contains("add_numbers"));
    let outside = json!({"query": "x", "with": "y", "paths": ["../x"]});
    assert_eq!(web.post("/api/replace", outside).0, 400);
}

#[test]
fn a_command_that_wants_the_network_waits_for_the_person() {
    let write = if cfg!(windows) {
        "echo yes> made.txt"
    } else {
        "echo yes > made.txt"
    };
    let run = call_tool("run_command", json!({"command": write, "network": true}));
    let web = Web::start(
        "ask",
        vec![
            run.clone(),
            json!({"content": "Refused."}),
            run,
            json!({"content": "Done."}),
        ],
    );
    let made = web.dir.join("project").join("made.txt");
    for (answer, task) in [("no", 1), ("yes", 2)] {
        assert_eq!(web.post("/api/task", json!({"text": "go"})).0, 200);
        let (_, news) = web.until(|_, news| !news["ask"].is_null());
        assert!(!made.exists(), "nothing runs before the answer");
        // One task at a time.
        assert_eq!(web.post("/api/task", json!({"text": "more"})).0, 400);
        let id = news["ask"]["id"].as_u64().unwrap();
        let reply = json!({"id": id, "answer": answer});
        assert_eq!(web.post("/api/answer", reply).0, 200);
        web.finished(task);
        assert_eq!(made.exists(), answer == "yes", "after {answer}");
    }
}

#[test]
fn stop_ends_a_command_that_would_run_for_long() {
    // Writes a file only if it is left running.
    let slow = if cfg!(windows) {
        "ping -n 8 127.0.0.1 >nul && echo late> late.txt"
    } else {
        "sleep 6 && echo late > late.txt"
    };
    let web = Web::start(
        "stop",
        vec![call_tool(
            "run_command",
            json!({"command": slow, "network": true}),
        )],
    );
    web.post("/api/task", json!({"text": "wait"}));
    let (_, news) = web.until(|_, news| !news["ask"].is_null());
    let id = news["ask"]["id"].as_u64().unwrap();
    web.post("/api/answer", json!({"id": id, "answer": "yes"}));
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(web.post("/api/stop", json!({})).0, 200);
    let events = web.finished(1);
    assert_eq!(events.last().unwrap()["reason"], "stopped", "{events:#?}");
    std::thread::sleep(Duration::from_secs(7));
    assert!(!web.dir.join("project").join("late.txt").exists());
}
