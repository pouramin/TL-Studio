//! Talks to a tool server that speaks the Model Context Protocol over its
//! standard input and output.

use crate::tools::{is_private_name, kill_group, plain};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// Starting may mean downloading the server first.
const ANSWER_LIMIT: Duration = Duration::from_secs(180);

/// One entry of the catalog of outside tool servers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Server {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// Variables the server is started with.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
}

/// A folder of our own that confined commands cannot write to.
fn neutral_folder() -> Option<std::path::PathBuf> {
    let home = std::env::var_os(if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "HOME"
    })?;
    let folder = std::path::PathBuf::from(home).join(".cache/tl-studio/tools");
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

pub struct Client {
    child: Child,
    input: ChildStdin,
    output: Lines<BufReader<ChildStdout>>,
    next: u64,
}

impl Client {
    pub async fn start(server: &Server, root: &Path) -> Result<Self, String> {
        // On Windows `npx` and its like are scripts only `cmd` can start.
        let mut command = if cfg!(windows) {
            let mut c = Command::new("cmd");
            c.arg("/C").arg(&server.command);
            c
        } else {
            Command::new(&server.command)
        };
        // `npx` prefers a package found in the folder it starts in, and obeys
        // its `.npmrc`: start it where the project cannot put either.
        let runner = ["npx", "npm", "pnpm", "bunx", "yarn"].contains(&server.command.as_str());
        let folder = match runner.then(neutral_folder).flatten() {
            Some(folder) => folder,
            None => plain(root),
        };
        #[cfg(windows)]
        command.creation_flags(crate::tools::NO_WINDOW);
        command
            .env("NoDefaultCurrentDirectoryInExePath", "1")
            .args(&server.args)
            .current_dir(folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        for (name, _) in std::env::vars_os() {
            if is_private_name(&name.to_string_lossy()) {
                command.env_remove(name);
            }
        }
        // After the removal, so that what the person gave this server stays.
        command.envs(&server.env);
        #[cfg(unix)]
        command.process_group(0);
        let mut child = command
            .spawn()
            .map_err(|e| format!("{}: {e}", server.command))?;
        let input = child.stdin.take().ok_or("no input pipe")?;
        let output = child.stdout.take().ok_or("no output pipe")?;
        let mut client = Self {
            child,
            input,
            output: BufReader::new(output).lines(),
            next: 0,
        };
        client
            .request(
                "initialize",
                json!({"protocolVersion": "2025-06-18", "capabilities": {},
                       "clientInfo": {"name": "tl-studio", "version": env!("CARGO_PKG_VERSION")}}),
            )
            .await?;
        client
            .send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
            .await?;
        Ok(client)
    }

    async fn send(&mut self, message: &Value) -> Result<(), String> {
        let line = format!("{message}\n");
        self.input
            .write_all(line.as_bytes())
            .await
            .map_err(|e| format!("tool server: {e}"))
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next += 1;
        let id = self.next;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await?;
        let answer = async {
            loop {
                let line = self
                    .output
                    .next_line()
                    .await
                    .map_err(|e| format!("tool server: {e}"))?
                    .ok_or("the tool server stopped")?;
                let Ok(mut message) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                // Its own requests and notifications are not answers.
                if message["id"] == id && message.get("method").is_none() {
                    if let Some(error) = message.get("error") {
                        return Err(format!("tool server: {error}"));
                    }
                    return Ok(message["result"].take());
                }
            }
        };
        tokio::time::timeout(ANSWER_LIMIT, answer)
            .await
            .map_err(|_| "the tool server did not answer".to_string())?
    }

    /// The server's tools, with their parameters.
    pub async fn tools(&mut self) -> Result<Vec<Value>, String> {
        let result = self.request("tools/list", json!({})).await?;
        Ok(result["tools"].as_array().cloned().unwrap_or_default())
    }

    /// Runs one tool; the text of what it returned.
    pub async fn call(&mut self, name: &str, arguments: Value) -> Result<String, String> {
        let result = self
            .request("tools/call", json!({"name": name, "arguments": arguments}))
            .await?;
        let text: Vec<&str> = result["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["text"].as_str())
            .collect();
        let text = text.join("\n");
        if result["isError"] == true {
            return Err(text);
        }
        Ok(text)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        if let Some(pid) = self.child.id() {
            kill_group(pid);
        }
    }
}
