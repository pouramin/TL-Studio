//! The loop and the tools against a local server that answers like each provider.

use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tl_agent::anthropic_api::Claude;
use tl_agent::openai_api::OpenAiCompatible;
use tl_agent::providers::Protocol;
use tl_agent::tools::{Toolbox, specs};
use tl_agent::{Conversation, End, Event, Limits, ToolCall, ToolOutput, run};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

struct Project(PathBuf);

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("tl-agent-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (path, content) in files {
            let full = root.join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, content).unwrap();
        }
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn tools(&self) -> Toolbox {
        Toolbox::open(&self.0, Box::new(|_| false)).unwrap()
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

async fn call(tools: &mut Toolbox, name: &str, input: Value) -> ToolOutput {
    tools
        .run(&ToolCall {
            id: "1".into(),
            name: name.into(),
            input: Ok(input),
        })
        .await
}

/// Answers each request with the next reply and keeps what was asked.
async fn serve(
    content_type: &'static str,
    replies: Vec<String>,
) -> (String, Arc<Mutex<Vec<Value>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        for reply in replies {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let body = loop {
                let mut chunk = [0; 4096];
                let n = socket.read(&mut chunk).await.unwrap();
                assert!(n > 0, "the request ended early");
                request.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&request);
                let Some((head, body)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                let length: usize = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length: ")?
                            .parse()
                            .ok()
                    })
                    .unwrap();
                if body.len() >= length {
                    break serde_json::from_str(body).unwrap();
                }
            };
            log.lock().unwrap().push(body);
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: {content_type}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                reply.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
        }
    });
    (url, seen)
}

const SOURCE: [(&str, &str); 2] = [
    (
        "a.py",
        "def greet(name):\n    return name\n\ngreet(\"a\")\n",
    ),
    ("b.py", "from a import greet\r\nprint(greet(\"b\"))\r\n"),
];

fn edits() -> Value {
    json!({"edits": [
        {"path": "a.py", "line": 1, "old": "(name)", "new": "(name, loud)"},
        {"path": "a.py", "line": 4, "old": "\"a\")", "new": "\"a\", False)"},
        {"path": "b.py", "line": 2, "old": "\"b\")", "new": "\"b\", False)"},
    ]})
}

fn assert_edited(project: &Project) {
    assert_eq!(
        project.read("a.py"),
        "def greet(name, loud):\n    return name\n\ngreet(\"a\", False)\n"
    );
    assert_eq!(
        project.read("b.py"),
        "from a import greet\r\nprint(greet(\"b\", False))\r\n"
    );
}

/// A reply as chat completions streams it, with the arguments in two pieces.
fn chunks(text: &str, calls: &[(&str, &str, String)], finish: &str) -> String {
    let mut all = vec![json!({"choices": [{"delta": {"role": "assistant", "content": text}}]})];
    for (index, (id, name, arguments)) in calls.iter().enumerate() {
        let (head, tail) = arguments.split_at(arguments.len() / 2);
        all.push(json!({"choices": [{"delta": {"tool_calls": [
            {"index": index, "id": id, "type": "function",
             "function": {"name": name, "arguments": head}}]}}]}));
        all.push(json!({"choices": [{"delta": {"tool_calls": [
            {"index": index, "function": {"arguments": tail}}]}}]}));
    }
    all.push(json!({"choices": [{"delta": {}, "finish_reason": finish}]}));
    all.push(
        json!({"choices": [], "usage": {"prompt_tokens": 10, "completion_tokens": 5,
        "prompt_tokens_details": {"cached_tokens": 4}}}),
    );
    let mut body: String = all.iter().map(|e| format!("data: {e}\n\n")).collect();
    body.push_str("data: [DONE]\n\n");
    body
}

const SSE: &str = "text/event-stream";

#[tokio::test]
async fn openai_compatible_runs_tools_and_reports_back() {
    let project = Project::new("openai", &SOURCE);
    let first = chunks(
        "",
        &[
            ("c1", "edit_lines", edits().to_string()),
            ("c2", "callers", "{oops".into()),
        ],
        "tool_calls",
    );
    let (url, seen) = serve(SSE, vec![first, chunks("Done.", &[], "stop")]).await;

    let mut chat = OpenAiCompatible::new("m", "system", &specs(), "task", &url, None).unwrap();
    let mut shown = String::new();
    let outcome = run(
        &mut chat,
        &mut project.tools(),
        Limits::default(),
        |event| {
            if let Event::Text(text) = event {
                shown.push_str(text);
            }
        },
    )
    .await
    .unwrap();

    assert_eq!((outcome.end, outcome.turns), (End::Done, 2));
    assert_eq!(outcome.usage.total(), 30);
    assert_eq!(shown, "Done.");
    assert_edited(&project);
    let seen = seen.lock().unwrap();
    let messages = seen[1]["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 5);
    assert_eq!(messages[2]["tool_calls"][1]["function"]["arguments"], "{}");
    let changed = messages[3]["content"].as_str().unwrap();
    assert!(
        changed.starts_with("Changed 3 lines in 2 files:\n"),
        "{changed}"
    );
    assert!(
        changed.contains("b.py:2: print(greet(\"b\", False))"),
        "{changed}"
    );
    assert!(
        messages[4]["content"]
            .as_str()
            .unwrap()
            .contains("not valid JSON")
    );
}

#[tokio::test]
async fn a_saved_conversation_goes_on() {
    let project = Project::new("resume", &SOURCE);
    let reply = || chunks("Hi.", &[], "stop");
    let (url, seen) = serve(SSE, vec![reply(), reply()]).await;
    let mut first = OpenAiCompatible::new("m", "s", &specs(), "one", &url, None).unwrap();
    run(&mut first, &mut project.tools(), Limits::default(), |_| {})
        .await
        .unwrap();

    let mut second = OpenAiCompatible::new("m", "s", &specs(), "unused", &url, None).unwrap();
    second.restore(first.history().unwrap()).unwrap();
    second.add_user("two");
    run(&mut second, &mut project.tools(), Limits::default(), |_| {})
        .await
        .unwrap();

    let seen = seen.lock().unwrap();
    let said: Vec<&str> = seen[1]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["content"].as_str().unwrap())
        .collect();
    assert_eq!(said, ["s", "one", "Hi.", "two"]);
}

#[tokio::test]
async fn a_saved_claude_conversation_goes_on() {
    let project = Project::new("claude-resume", &SOURCE);
    let reply = || events(&[json!({"type": "text", "text": "Hi."})], "end_turn");
    let (url, seen) = serve(SSE, vec![reply(), reply()]).await;
    let new = |task| {
        Claude::new(
            "claude-opus-5-6",
            "medium",
            "s",
            &specs(),
            task,
            Some(&url),
            Some("test-key"),
        )
        .unwrap()
    };
    let mut first = new("one");
    run(&mut first, &mut project.tools(), Limits::default(), |_| {})
        .await
        .unwrap();

    let mut second = new("unused");
    second.restore(first.history().unwrap()).unwrap();
    second.add_user("two");
    run(&mut second, &mut project.tools(), Limits::default(), |_| {})
        .await
        .unwrap();

    let seen = seen.lock().unwrap();
    let messages = seen[1]["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[1]["role"], "assistant");
    assert_eq!(messages[1]["content"][0]["text"], "Hi.");
}

/// A reply as the Messages API streams it.
fn events(blocks: &[Value], stop_reason: &str) -> String {
    let mut all = vec![
        json!({"type": "message_start", "message": {"id": "msg", "type": "message",
        "role": "assistant", "model": "claude-opus-5-6", "content": [], "stop_reason": null,
        "stop_sequence": null, "usage": {"input_tokens": 7, "output_tokens": 1}}}),
    ];
    for (index, block) in blocks.iter().enumerate() {
        let (start, delta) = match block["type"].as_str().unwrap() {
            "text" => (
                json!({"type": "text", "text": ""}),
                json!({"type": "text_delta", "text": block["text"]}),
            ),
            _ => (
                json!({"type": "tool_use", "id": block["id"], "name": block["name"], "input": {}}),
                json!({"type": "input_json_delta", "partial_json": block["input"].to_string()}),
            ),
        };
        all.push(json!({"type": "content_block_start", "index": index, "content_block": start}));
        all.push(json!({"type": "content_block_delta", "index": index, "delta": delta}));
        all.push(json!({"type": "content_block_stop", "index": index}));
    }
    all.push(json!({"type": "message_delta", "delta": {"stop_reason": stop_reason, "stop_sequence": null},
        "usage": {"output_tokens": 3}}));
    all.push(json!({"type": "message_stop"}));
    all.iter()
        .map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap()))
        .collect()
}

#[tokio::test]
async fn claude_runs_tools_and_sends_the_whole_history() {
    let project = Project::new("claude", &SOURCE);
    let first = events(
        &[json!({"type": "tool_use", "id": "t1", "name": "edit_lines", "input": edits()})],
        "tool_use",
    );
    let last = events(&[json!({"type": "text", "text": "Done."})], "end_turn");
    let (url, seen) = serve("text/event-stream", vec![first, last]).await;

    let mut chat = Claude::new(
        "claude-opus-5-6",
        "medium",
        "system",
        &specs(),
        "task",
        Some(&url),
        Some("test-key"),
    )
    .unwrap();
    let outcome = run(&mut chat, &mut project.tools(), Limits::default(), |_| {})
        .await
        .unwrap();

    assert_eq!((outcome.end, outcome.turns), (End::Done, 2));
    assert_edited(&project);
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0]["fallbacks"], "default");
    assert_eq!(seen[0]["output_config"]["effort"], "medium");
    let messages = seen[1]["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[1]["content"][0]["type"], "tool_use");
    assert_eq!(messages[2]["content"][0]["tool_use_id"], "t1");
}

#[tokio::test]
async fn a_cut_off_reply_runs_nothing() {
    let project = Project::new("cut", &SOURCE);
    let call = (
        "c1",
        "write_file",
        "{\"path\":\"a.py\",\"content\":\"\"}".to_string(),
    );
    let (url, _) = serve(SSE, vec![chunks("", &[call], "length")]).await;
    let mut chat = OpenAiCompatible::new("m", "s", &specs(), "t", &url, None).unwrap();
    let outcome = run(&mut chat, &mut project.tools(), Limits::default(), |_| {})
        .await
        .unwrap();
    assert!(matches!(outcome.end, End::Stopped(_)));
    assert_eq!(project.read("a.py"), SOURCE[0].1);
}

#[tokio::test]
async fn edits_apply_all_or_not_at_all() {
    let project = Project::new("atomic", &SOURCE);
    let mut tools = project.tools();
    let result = call(
        &mut tools,
        "edit_lines",
        json!({"edits": [
            {"path": "a.py", "line": 1, "old": "name", "new": "who"},
            {"path": "b.py", "line": 2, "old": "absent", "new": "x"},
        ]}),
    )
    .await;
    assert!(result.is_error);
    assert!(
        result.content.contains("b.py:2: `old` occurs 0 times"),
        "{}",
        result.content
    );
    assert_eq!(project.read("a.py"), SOURCE[0].1);
}

#[tokio::test]
async fn files_outside_the_project_and_secrets_are_refused() {
    let project = Project::new("paths", &[("a.py", "x = 1\n"), (".env", "KEY=1\n")]);
    let mut tools = project.tools();
    for path in [
        "../outside.txt",
        "/etc/hostname",
        ".env",
        ".git/config",
        ".tlstudio/index.db",
    ] {
        for name in ["read_file", "write_file"] {
            let input = match name {
                "read_file" => json!({"path": path}),
                _ => json!({"path": path, "content": "x"}),
            };
            assert!(
                call(&mut tools, name, input).await.is_error,
                "{name} {path}"
            );
        }
    }
    let found = call(&mut tools, "search", json!({"pattern": "="})).await;
    assert_eq!(found.content, "a.py:1: x = 1\n");
    let listed = call(&mut tools, "list_files", json!({})).await;
    assert_eq!(listed.content, "a.py");
}

#[cfg(unix)]
#[tokio::test]
async fn links_are_not_followed() {
    let project = Project::new("links", &[("a.py", "")]);
    std::os::unix::fs::symlink("/etc", project.0.join("out")).unwrap();
    let mut tools = project.tools();
    assert!(
        call(&mut tools, "read_file", json!({"path": "out/hostname"}))
            .await
            .is_error
    );
}

#[tokio::test]
async fn commands_need_permission() {
    let project = Project::new("commands", &[]);
    let refused = call(
        &mut project.tools(),
        "run_command",
        json!({"command": "echo hi"}),
    )
    .await;
    assert!(refused.is_error);
    let mut allowed = Toolbox::open(&project.0, Box::new(|_| true)).unwrap();
    let ran = call(&mut allowed, "run_command", json!({"command": "echo hi"})).await;
    assert!(
        !ran.is_error && ran.content.contains("hi"),
        "{}",
        ran.content
    );
}

#[tokio::test]
async fn a_model_going_round_in_circles_is_told_and_then_stopped() {
    let project = Project::new("circles", &SOURCE);
    let again = || {
        chunks(
            "",
            &[("c", "read_file", r#"{"path":"a.py"}"#.into())],
            "tool_calls",
        )
    };
    let (url, seen) = serve(SSE, (0..6).map(|_| again()).collect()).await;
    let mut chat = OpenAiCompatible::new("m", "s", &specs(), "task", &url, None).unwrap();
    let outcome = run(&mut chat, &mut project.tools(), Limits::default(), |_| {})
        .await
        .unwrap();
    assert_eq!(outcome.turns, 6);
    assert!(matches!(outcome.end, End::Stopped(why) if why.contains("same step")));
    let seen = seen.lock().unwrap();
    let last = seen[3]["messages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert!(
        last["content"]
            .as_str()
            .unwrap()
            .contains("same call 3 times")
    );
}

#[tokio::test]
async fn the_agent_asks_only_where_someone_can_answer() {
    let project = Project::new("ask", &SOURCE);
    let mut tools = project.tools();
    let input = json!({"question": "Which colour?", "options": ["blue", "red"]});
    assert!(call(&mut tools, "ask_user", input.clone()).await.is_error);
    tools.set_question(Box::new(|_, options| options.first().cloned()));
    let answer = call(&mut tools, "ask_user", input).await;
    assert_eq!(answer.content, "The person answered: blue");
}

#[tokio::test]
async fn the_responses_protocol_runs_tools_and_sends_reasoning_back() {
    let project = Project::new("responses", &SOURCE);
    let events = |all: Vec<Value>| {
        all.iter()
            .map(|e| format!("data: {e}\n\n"))
            .collect::<String>()
    };
    let done = json!({"type": "response.completed", "response": {"model": "r",
        "usage": {"input_tokens": 10, "output_tokens": 5,
        "input_tokens_details": {"cached_tokens": 4}}}});
    let first = events(vec![
        json!({"type": "response.output_item.done", "item":
            {"type": "reasoning", "id": "rs", "summary": [], "encrypted_content": "secret"}}),
        json!({"type": "response.output_item.done", "item": {"type": "function_call",
            "call_id": "c1", "name": "read_file", "arguments": r#"{"path":"a.py"}"#}}),
        done.clone(),
    ]);
    let second = events(vec![
        json!({"type": "response.output_text.delta", "delta": "Done."}),
        done,
    ]);
    let (url, seen) = serve(SSE, vec![first, second]).await;
    let mut chat = OpenAiCompatible::new("m", "s", &specs(), "task", &url, None)
        .unwrap()
        .speaking(Protocol::Responses);
    let outcome = run(&mut chat, &mut project.tools(), Limits::default(), |_| {})
        .await
        .unwrap();
    assert_eq!((outcome.end, outcome.usage.total()), (End::Done, 30));
    let seen = seen.lock().unwrap();
    let input = seen[1]["input"].as_array().unwrap();
    assert_eq!(seen[1]["store"], false);
    assert_eq!(input[2]["encrypted_content"], "secret");
    assert_eq!(input[3]["type"], "function_call");
    assert_eq!(input[4]["call_id"], "c1");
    assert!(input[4]["output"].as_str().unwrap().contains("def greet"));
    assert!(seen[0]["tools"][0]["name"].is_string());
}

#[tokio::test]
async fn gemini_runs_tools_and_gets_its_signature_back() {
    let project = Project::new("gemini", &SOURCE);
    let event = |parts: Value| {
        format!(
            "data: {}\n\n",
            json!({"candidates": [{"content": {"role": "model", "parts": parts},
                "finishReason": "STOP"}],
                "usageMetadata": {"promptTokenCount": 10, "candidatesTokenCount": 5}})
        )
    };
    let call = json!([{"functionCall": {"name": "read_file", "args": {"path": "a.py"}},
        "thoughtSignature": "sig"}]);
    let (url, seen) = serve(SSE, vec![event(call), event(json!([{"text": "Done."}]))]).await;
    let mut chat = OpenAiCompatible::new("models/g", "be brief", &specs(), "task", &url, None)
        .unwrap()
        .speaking(Protocol::Gemini);
    let outcome = run(&mut chat, &mut project.tools(), Limits::default(), |_| {})
        .await
        .unwrap();
    assert_eq!(outcome.end, End::Done);
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0]["systemInstruction"]["parts"][0]["text"], "be brief");
    assert!(seen[0]["tools"][0]["functionDeclarations"][0]["parametersJsonSchema"].is_object());
    let contents = seen[1]["contents"].as_array().unwrap();
    assert_eq!(contents[1]["parts"][0]["thoughtSignature"], "sig");
    let answer = &contents[2]["parts"][0]["functionResponse"];
    assert_eq!(answer["name"], "read_file");
    assert!(answer.get("id").is_none());
    assert!(
        answer["response"]["result"]
            .as_str()
            .unwrap()
            .contains("def greet")
    );
}
