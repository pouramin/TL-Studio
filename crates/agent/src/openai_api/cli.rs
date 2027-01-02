//! An account's own command line program as the model: OpenAI's Codex or
//! Anthropic's Claude Code, signed in by the person. It is asked only what to
//! say or which of our tools to call; its own tools are turned off, and ours
//! stay with this program.

use super::Partial;
use crate::lsp::installed;
use crate::tools::{is_private_name, kill_group};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

const LIMIT: Duration = Duration::from_secs(600);

const RULES: &str = "You are the model behind a coding agent. The agent owns the project, \
the permissions and the running of tools. Do not read files, run commands, browse or use \
any tool of your own. Decide only the next assistant output for the conversation given. \
To use one of the listed tools, name it in toolCalls with its arguments as a JSON text of \
one object, and stop; the result comes in the next turn. Otherwise put your answer in \
text and leave toolCalls empty.";

/// The variable that tells which program to run, and the package it comes in.
fn named(program: &str) -> (&'static str, &'static str) {
    match program {
        "codex" => ("TL_STUDIO_CODEX_EXECUTABLE", "@openai/codex"),
        _ => ("TL_STUDIO_CLAUDE_EXECUTABLE", "@anthropic-ai/claude-code"),
    }
}

/// The person's choice, then the installed program, then `npx`. `codex_home`
/// keeps Codex's sign-in and settings apart from those of the person's own use.
pub fn command(program: &str, codex_home: Option<&Path>) -> Result<Command, String> {
    let (variable, package) = named(program);
    let own = std::env::var_os(variable).map(PathBuf::from);
    let mut command = match own.or_else(|| installed(program)) {
        Some(path) => Command::new(path),
        None => {
            let npx = installed("npx")
                .ok_or_else(|| format!("{program} is not installed, and neither is Node.js"))?;
            let mut c = Command::new(npx);
            c.args(["--yes", package]);
            c
        }
    };
    // Keys in the environment would be used, and billed, in place of the account.
    for (name, _) in std::env::vars_os() {
        if is_private_name(&name.to_string_lossy()) {
            command.env_remove(name);
        }
    }
    if let (Some(home), "codex") = (codex_home, program) {
        std::fs::create_dir_all(home).map_err(|e| e.to_string())?;
        command.env("CODEX_HOME", home);
    }
    command
        .env("NO_COLOR", "1")
        .current_dir(std::env::temp_dir())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(crate::tools::NO_WINDOW);
    #[cfg(unix)]
    command.process_group(0);
    Ok(command)
}

fn schema() -> Value {
    json!({"type": "object", "additionalProperties": false,
        "required": ["text", "toolCalls"],
        "properties": {"text": {"type": "string"}, "toolCalls": {"type": "array",
            "items": {"type": "object", "additionalProperties": false,
                "required": ["name", "arguments"],
                "properties": {"name": {"type": "string"},
                    "arguments": {"type": "string"}}}}}})
}

fn prompt(body: &Value) -> String {
    let mut messages = body["messages"].clone();
    for message in messages.as_array_mut().into_iter().flatten() {
        for part in message["content"].as_array_mut().into_iter().flatten() {
            if part["type"] == "image_url" {
                *part = json!({"type": "text", "text": "[a picture, which cannot be shown here]"});
            }
        }
    }
    let tools: Vec<&Value> = body["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| &t["function"])
        .collect();
    json!({"model": body["model"], "tools": tools, "messages": messages}).to_string()
}

/// Takes `{text, toolCalls}` into the reply.
fn read(
    partial: &mut Partial,
    answer: &Value,
    on_text: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let text = answer["text"].as_str().ok_or("the answer holds no text")?;
    if !text.is_empty() {
        partial.text.push_str(text);
        on_text(text);
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_micros());
    for (i, call) in answer["toolCalls"]
        .as_array()
        .into_iter()
        .flatten()
        .take(64)
        .enumerate()
    {
        let field = |name: &str| call[name].as_str().unwrap_or_default().to_string();
        partial.calls.push((
            format!("cli_{stamp}_{i}"),
            field("name"),
            field("arguments"),
        ));
    }
    partial.finish = "stop".into();
    Ok(())
}

pub(super) async fn turn(
    body: &Value,
    program: &str,
    codex_home: Option<&Path>,
    on_text: &mut dyn FnMut(&str),
) -> Result<Partial, String> {
    let model = body["model"].as_str().unwrap_or_default().to_string();
    let work = async {
        if program == "codex" {
            codex(body, &model, codex_home).await
        } else {
            claude(body, &model).await
        }
    };
    let (answer, mut partial) = tokio::time::timeout(LIMIT, work)
        .await
        .map_err(|_| format!("{program} did not answer in time"))??;
    read(&mut partial, &answer, on_text)?;
    Ok(partial)
}

async fn claude(body: &Value, model: &str) -> Result<(Value, Partial), String> {
    let schema = schema().to_string();
    let mut command = command("claude", None)?;
    command.args([
        "-p",
        "--no-session-persistence",
        "--disable-slash-commands",
        "--tools",
        "",
        "--disallowedTools",
        "mcp__*",
        "--strict-mcp-config",
        "--output-format",
        "json",
        "--json-schema",
        &schema,
        "--system-prompt",
        RULES,
    ]);
    if model != "default" {
        command.args(["--model", model]);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("claude: {e}"))?;
    let mut input = child.stdin.take().ok_or("no input pipe")?;
    let text = prompt(body);
    let send = async move {
        let _ = input.write_all(text.as_bytes()).await;
    };
    let (_, output) = tokio::join!(send, child.wait_with_output());
    let output = output.map_err(|e| e.to_string())?;
    let result: Value = serde_json::from_slice(&output.stdout).map_err(|_| {
        let said = String::from_utf8_lossy(&output.stderr);
        let said: String = said.trim().chars().take(400).collect();
        format!("claude answered nothing readable: {said}")
    })?;
    if result["is_error"] == true {
        return Err(format!("claude: {}", result["result"]));
    }
    let usage = &result["usage"];
    let count = |name: &str| usage[name].as_u64().unwrap_or(0);
    let cached = count("cache_read_input_tokens");
    let partial = Partial {
        prompt: count("input_tokens") + cached + count("cache_creation_input_tokens"),
        cached,
        output: count("output_tokens"),
        ..Partial::default()
    };
    Ok((result["structured_output"].clone(), partial))
}

/// Codex is spoken to as an app server: one thread and one turn, then it ends.
async fn codex(body: &Value, model: &str, home: Option<&Path>) -> Result<(Value, Partial), String> {
    let mut command = command("codex", home)?;
    let mut child = command
        .args(["app-server", "--stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("codex: {e}"))?;
    let pid = child.id();
    let mut input = child.stdin.take().ok_or("no input pipe")?;
    let mut lines = BufReader::new(child.stdout.take().ok_or("no output pipe")?).lines();
    let work = async {
        let mut send = async |message: Value| {
            input
                .write_all(format!("{message}\n").as_bytes())
                .await
                .map_err(|e| format!("codex: {e}"))
        };
        send(
            json!({"id": 1, "method": "initialize", "params": {"clientInfo":
            {"name": "tl_studio", "title": "TL Studio", "version": env!("CARGO_PKG_VERSION")},
            "capabilities": null}}),
        )
        .await?;
        let mut said = String::new();
        let partial = Partial::default();
        loop {
            let line = lines
                .next_line()
                .await
                .map_err(|e| format!("codex: {e}"))?
                .ok_or("codex stopped; is it signed in?")?;
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if !message["error"].is_null() && !message["id"].is_null() {
                return Err(format!("codex: {}", message["error"]["message"]));
            }
            let params = &message["params"];
            match (message["id"].as_u64(), message["method"].as_str()) {
                (Some(1), None) => {
                    send(json!({"method": "initialized"})).await?;
                    let mut thread = json!({"modelProvider": "openai",
                        "cwd": std::env::temp_dir(), "approvalPolicy": "never",
                        "sandbox": "read-only", "ephemeral": true,
                        "config": {"features.shell_tool": false,
                            "features.unified_exec": false, "features.plugins": false,
                            "features.multi_agent": false, "features.apps": false,
                            "web_search": "disabled"}});
                    if model != "default" {
                        thread["model"] = model.into();
                    }
                    send(json!({"id": 2, "method": "thread/start", "params": thread})).await?;
                }
                (Some(2), None) => {
                    let id = message["result"]["thread"]["id"].clone();
                    let text = format!("{RULES}\n\n{}", prompt(body));
                    send(
                        json!({"id": 3, "method": "turn/start", "params": {"threadId": id,
                        "input": [{"type": "text", "text": text, "text_elements": []}],
                        "outputSchema": schema()}}),
                    )
                    .await?;
                }
                (None, Some("item/completed")) if params["item"]["type"] == "agentMessage" => {
                    said = params["item"]["text"].as_str().unwrap_or_default().into();
                }
                (None, Some("turn/completed")) => {
                    if params["turn"]["status"] != "completed" {
                        return Err(format!("codex: {}", params["turn"]["error"]["message"]));
                    }
                    let answer = serde_json::from_str(&said)
                        .map_err(|_| "codex did not answer in the shape asked".to_string())?;
                    return Ok((answer, partial));
                }
                _ => {}
            }
        }
    };
    let result = work.await;
    if let Some(pid) = pid {
        kill_group(pid);
    }
    result
}
