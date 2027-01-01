//! Errors as an editor would show them, from a language server the person has
//! installed, over the Language Server Protocol. Nothing here is needed to
//! run; without the server there are simply no such errors to report.

use crate::sandbox;
use crate::tools::{is_private_name, kill_group, plain};
use serde_json::{Value, json};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

const FIRST_LIMIT: Duration = Duration::from_secs(90);
/// Servers report in stages; this long without more means they are done.
const QUIET: Duration = Duration::from_secs(3);
const MAX_MESSAGE: usize = 16 * 1024 * 1024;
const MAX_SHOWN: usize = 40;

/// How to start a server for one kind of file.
pub struct LanguageServer {
    pub command: &'static str,
    pub args: &'static [&'static str],
    pub language: &'static str,
    /// Said when it is not installed.
    pub install: &'static str,
}

/// Rust is not here: `cargo check`, which the project's checks run, is the
/// compiler's own word and needs no server.
pub fn server_for(path: &str) -> Option<LanguageServer> {
    let script = |language| LanguageServer {
        command: "typescript-language-server",
        args: &["--stdio"],
        language,
        install: "npm install -g typescript-language-server typescript",
    };
    Some(match path.rsplit('.').next()? {
        "ts" | "mts" | "cts" => script("typescript"),
        "tsx" => script("typescriptreact"),
        "js" | "mjs" | "cjs" => script("javascript"),
        "jsx" => script("javascriptreact"),
        "py" => LanguageServer {
            command: "pyright-langserver",
            args: &["--stdio"],
            language: "python",
            install: "npm install -g pyright",
        },
        "go" => LanguageServer {
            command: "gopls",
            args: &[],
            language: "go",
            install: "go install golang.org/x/tools/gopls@latest",
        },
        _ => return None,
    })
}

/// Where `command` is on PATH.
pub fn installed(command: &str) -> Option<std::path::PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        &[".cmd", ".exe"]
    } else {
        &[""]
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| {
            names
                .iter()
                .map(move |ext| dir.join(format!("{command}{ext}")))
        })
        .find(|p| p.is_file())
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(pid) = self.0.id() {
            kill_group(pid);
        }
    }
}

fn prepare(command: &mut Command, root: &Path) {
    command
        .current_dir(plain(root))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    for (name, _) in std::env::vars_os() {
        if is_private_name(&name.to_string_lossy()) {
            command.env_remove(name);
        }
    }
    #[cfg(unix)]
    command.process_group(0);
}

async fn send(input: &mut ChildStdin, message: Value) -> Result<(), String> {
    let body = message.to_string();
    let framed = format!("Content-Length: {}\r\n\r\n{body}", body.len());
    input
        .write_all(framed.as_bytes())
        .await
        .map_err(|e| format!("language server: {e}"))
}

async fn receive(output: &mut BufReader<ChildStdout>) -> Result<Value, String> {
    let stopped = |_| "the language server stopped".to_string();
    let mut length = 0;
    loop {
        let mut line = String::new();
        if output.read_line(&mut line).await.map_err(stopped)? == 0 {
            return Err("the language server stopped".into());
        }
        if line.trim().is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length:") {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    if length > MAX_MESSAGE {
        return Err("the language server sent too much".into());
    }
    let mut body = vec![0; length];
    output.read_exact(&mut body).await.map_err(stopped)?;
    serde_json::from_slice(&body).map_err(|e| format!("language server: {e}"))
}

fn uri(path: &Path) -> String {
    let mut out = String::from("file://");
    let path = plain(path).to_string_lossy().replace('\\', "/");
    if !path.starts_with('/') {
        out.push('/');
    }
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~:".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A server may write the same file's address with other escapes.
fn same_file(a: &str, b: &str) -> bool {
    let tidy = |u: &str| u.replace("%3A", ":").replace("%3a", ":").to_lowercase();
    tidy(a) == tidy(b)
}

/// The errors and warnings of `file`, which is relative to `root`. The program
/// is run confined when `confined`.
pub async fn diagnostics(
    program: &Path,
    args: &[&str],
    language: &str,
    root: &Path,
    file: &str,
    confined: bool,
) -> Result<String, String> {
    let path = root.join(file);
    let content = std::fs::read_to_string(&path).map_err(|e| format!("{file}: {e}"))?;
    let program_name = program.to_string_lossy().into_owned();
    let child = if confined {
        sandbox::spawn(&program_name, args, root, false, |c| prepare(c, root))
    } else {
        let mut command = Command::new(program);
        command.args(args);
        prepare(&mut command, root);
        command.spawn()
    };
    let mut child = Running(child.map_err(|e| format!("{program_name}: {e}"))?);
    let mut input = child.0.stdin.take().ok_or("no input pipe")?;
    let mut output = BufReader::new(child.0.stdout.take().ok_or("no output pipe")?);
    let document = uri(&path);
    send(
        &mut input,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "processId": std::process::id(),
            "rootUri": uri(root),
            "workspaceFolders": [{"uri": uri(root), "name": "project"}],
            "capabilities": {"textDocument": {"publishDiagnostics": {}}},
        }}),
    )
    .await?;

    let mut found: Option<Vec<Value>> = None;
    let mut wait = FIRST_LIMIT;
    loop {
        // A message half read is lost with the server, which ends here anyway.
        let message = match tokio::time::timeout(wait, receive(&mut output)).await {
            Ok(message) => message?,
            Err(_) => break,
        };
        match message["method"].as_str() {
            None if message["id"] == 1 => {
                send(
                    &mut input,
                    json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
                )
                .await?;
                send(
                    &mut input,
                    json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
                        "textDocument": {"uri": document, "languageId": language,
                                         "version": 1, "text": content}}}),
                )
                .await?;
            }
            Some("textDocument/publishDiagnostics")
                if message["params"]["uri"]
                    .as_str()
                    .is_some_and(|u| same_file(u, &document)) =>
            {
                found = message["params"]["diagnostics"].as_array().cloned();
                wait = QUIET;
            }
            // The server asks us things and waits; say we have nothing.
            Some(method) if !message["id"].is_null() => {
                let result = match method {
                    "workspace/configuration" => {
                        let items = message["params"]["items"].as_array().map_or(0, Vec::len);
                        json!(vec![Value::Null; items])
                    }
                    _ => Value::Null,
                };
                send(
                    &mut input,
                    json!({"jsonrpc": "2.0", "id": message["id"], "result": result}),
                )
                .await?;
            }
            _ => {}
        }
    }
    let found = found.ok_or("the language server did not report in time")?;
    let mut lines: Vec<String> = found
        .iter()
        // 1 is an error, 2 a warning; the rest are hints.
        .filter(|d| d["severity"].as_u64().unwrap_or(1) <= 2)
        .map(|d| {
            let start = &d["range"]["start"];
            format!(
                "{file}:{}:{}: {}: {}",
                start["line"].as_u64().unwrap_or(0) + 1,
                start["character"].as_u64().unwrap_or(0) + 1,
                if d["severity"] == 2 {
                    "warning"
                } else {
                    "error"
                },
                d["message"].as_str().unwrap_or_default()
            )
        })
        .collect();
    let total = lines.len();
    lines.truncate(MAX_SHOWN);
    if total > MAX_SHOWN {
        lines.push(format!("... and {} more", total - MAX_SHOWN));
    }
    Ok(match total {
        0 => format!("No errors or warnings in {file}."),
        _ => lines.join("\n"),
    })
}
