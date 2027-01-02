//! Errors as an editor would show them, from a language server the person has
//! installed, over the Language Server Protocol. Nothing here is needed to
//! run; without the server there are simply no such errors to report.

use crate::sandbox;
use crate::tools::{is_private_name, kill_group, plain};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::mpsc;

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
pub fn installed(command: &str) -> Option<PathBuf> {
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
    // No console window of its own beside the app's.
    #[cfg(windows)]
    command.creation_flags(crate::tools::NO_WINDOW);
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

/// The server the editor keeps running for a file: those above, and for Rust
/// rust-analyzer, which is too slow to start for a single question.
pub fn editor_server_for(path: &str) -> Option<LanguageServer> {
    if path.ends_with(".rs") {
        return Some(LanguageServer {
            command: "rust-analyzer",
            args: &[],
            language: "rust",
            install: "rustup component add rust-analyzer",
        });
    }
    server_for(path)
}

const START_LIMIT: Duration = Duration::from_secs(40);
const ASK_LIMIT: Duration = Duration::from_secs(8);
const MAX_OFFERED: usize = 200;

/// A running server, asked again and again while the person types. Lines and
/// columns are from 0, columns in UTF-16 units, as the editor counts.
pub struct Session {
    // Dropped in this order: the server before the runtime that drives it.
    server: Running,
    input: ChildStdin,
    incoming: mpsc::Receiver<Value>,
    runtime: tokio::runtime::Runtime,
    root: PathBuf,
    asked: u64,
    /// Open documents: version and what was last sent.
    open: HashMap<String, (u64, String)>,
    found: HashMap<String, Vec<Value>>,
}

impl Session {
    pub fn start(
        program: &Path,
        args: &[&str],
        root: &Path,
        confined: bool,
    ) -> Result<Self, String> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let name = program.to_string_lossy().into_owned();
        let _inside = runtime.enter();
        let child = if confined {
            sandbox::spawn(&name, args, root, false, |c| prepare(c, root))
        } else {
            let mut command = Command::new(program);
            command.args(args);
            prepare(&mut command, root);
            command.spawn()
        };
        let mut server = Running(child.map_err(|e| format!("{name}: {e}"))?);
        let input = server.0.stdin.take().ok_or("no input pipe")?;
        let mut output = BufReader::new(server.0.stdout.take().ok_or("no output pipe")?);
        let (tell, incoming) = mpsc::channel(256);
        // A task of its own, so a wait that gives up never leaves half a
        // message behind.
        runtime.spawn(async move {
            while let Ok(message) = receive(&mut output).await {
                if tell.send(message).await.is_err() {
                    break;
                }
            }
        });
        drop(_inside);
        let mut session = Self {
            server,
            input,
            incoming,
            runtime,
            root: root.to_path_buf(),
            asked: 0,
            open: HashMap::new(),
            found: HashMap::new(),
        };
        let folder = uri(root);
        session.request(
            "initialize",
            json!({
                "processId": std::process::id(),
                "rootUri": folder,
                "workspaceFolders": [{"uri": folder, "name": "project"}],
                "capabilities": {"textDocument": {
                    "publishDiagnostics": {},
                    "synchronization": {},
                    "completion": {"completionItem": {"snippetSupport": false}},
                    "hover": {"contentFormat": ["plaintext", "markdown"]},
                    "definition": {},
                    "rename": {},
                }},
            }),
            START_LIMIT,
        )?;
        session.tell("initialized", json!({}))?;
        Ok(session)
    }

    /// Whether the server is still there.
    pub fn alive(&mut self) -> bool {
        matches!(self.server.0.try_wait(), Ok(None))
    }

    fn write(&mut self, message: Value) -> Result<(), String> {
        let input = &mut self.input;
        self.runtime.block_on(async {
            tokio::time::timeout(ASK_LIMIT, send(input, message))
                .await
                .map_err(|_| "the language server is not listening".to_string())?
        })
    }

    fn tell(&mut self, method: &str, params: Value) -> Result<(), String> {
        self.write(json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }

    fn next(&mut self, wait: Duration) -> Option<Value> {
        let incoming = &mut self.incoming;
        self.runtime
            .block_on(async { tokio::time::timeout(wait, incoming.recv()).await })
            .ok()
            .flatten()
    }

    /// What the server says on its own: diagnostics are kept, and its
    /// questions answered with nothing.
    fn hear(&mut self, message: Value) -> Result<(), String> {
        match message["method"].as_str() {
            Some("textDocument/publishDiagnostics") => {
                let about = message["params"]["uri"].as_str().unwrap_or_default();
                let known = self.open.keys().find(|k| same_file(k, about)).cloned();
                if let Some(known) = known {
                    let list = message["params"]["diagnostics"].as_array().cloned();
                    self.found.insert(known, list.unwrap_or_default());
                }
            }
            Some(method) if !message["id"].is_null() => {
                let result = if method == "workspace/configuration" {
                    let items = message["params"]["items"].as_array().map_or(0, Vec::len);
                    json!(vec![Value::Null; items])
                } else {
                    Value::Null
                };
                self.write(json!({"jsonrpc": "2.0", "id": message["id"], "result": result}))?;
            }
            _ => {}
        }
        Ok(())
    }

    fn request(&mut self, method: &str, params: Value, limit: Duration) -> Result<Value, String> {
        self.asked += 1;
        let id = self.asked;
        self.write(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        let until = Instant::now() + limit;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let message = self
                .next(left)
                .ok_or("the language server did not answer in time")?;
            if message["method"].is_null() && message["id"] == id {
                return match message["error"]["message"].as_str() {
                    Some(error) => Err(error.to_string()),
                    None => Ok(message["result"].clone()),
                };
            }
            self.hear(message)?;
        }
    }

    /// Tells the server what is in the editor now, saved or not.
    pub fn sync(&mut self, file: &str, language: &str, content: &str) -> Result<(), String> {
        let document = uri(&self.root.join(file));
        match self.open.get_mut(&document) {
            Some((_, sent)) if sent == content => Ok(()),
            Some((version, sent)) => {
                *version += 1;
                *sent = content.to_string();
                let version = *version;
                self.found.remove(&document);
                self.tell(
                    "textDocument/didChange",
                    json!({"textDocument": {"uri": document, "version": version},
                           "contentChanges": [{"text": content}]}),
                )
            }
            None => {
                self.open.insert(document.clone(), (1, content.to_string()));
                self.tell(
                    "textDocument/didOpen",
                    json!({"textDocument": {"uri": document, "languageId": language,
                                            "version": 1, "text": content}}),
                )
            }
        }
    }

    fn at(&self, file: &str, line: u64, column: u64) -> Value {
        json!({"textDocument": {"uri": uri(&self.root.join(file))},
               "position": {"line": line, "character": column}})
    }

    /// What could be written here; `typed` is the start of the word so far.
    pub fn complete(
        &mut self,
        file: &str,
        line: u64,
        column: u64,
        typed: &str,
    ) -> Result<Vec<Value>, String> {
        let position = self.at(file, line, column);
        let result = self.request("textDocument/completion", position, ASK_LIMIT)?;
        let items = result
            .as_array()
            .or_else(|| result["items"].as_array())
            .cloned()
            .unwrap_or_default();
        let word = column.saturating_sub(typed.encode_utf16().count() as u64);
        Ok(offered(items, typed, word))
    }

    /// What is known about the name here, as plain text.
    pub fn hover(&mut self, file: &str, line: u64, column: u64) -> Result<String, String> {
        let position = self.at(file, line, column);
        let result = self.request("textDocument/hover", position, ASK_LIMIT)?;
        Ok(hover_text(&result["contents"]))
    }

    /// Where the name here is defined, as files of the project.
    pub fn definition(
        &mut self,
        file: &str,
        line: u64,
        column: u64,
    ) -> Result<Vec<(String, u64, u64)>, String> {
        let position = self.at(file, line, column);
        let result = self.request("textDocument/definition", position, ASK_LIMIT)?;
        let list = match result {
            Value::Array(list) => list,
            Value::Null => Vec::new(),
            one => vec![one],
        };
        Ok(list
            .iter()
            .filter_map(|place| {
                let target = place["uri"].as_str().or(place["targetUri"].as_str())?;
                let range = if place["range"].is_null() {
                    &place["targetSelectionRange"]
                } else {
                    &place["range"]
                };
                Some((
                    within(&self.root, target)?,
                    range["start"]["line"].as_u64()?,
                    range["start"]["character"].as_u64()?,
                ))
            })
            .collect())
    }

    /// What must change in which files for the name here to become `new`.
    pub fn rename(
        &mut self,
        file: &str,
        line: u64,
        column: u64,
        new: &str,
    ) -> Result<Vec<(String, Vec<TextEdit>)>, String> {
        let mut position = self.at(file, line, column);
        position["newName"] = new.into();
        let result = self.request("textDocument/rename", position, START_LIMIT)?;
        workspace_edit(&self.root, &result)
    }

    /// The server's errors and warnings for a file it has been told about,
    /// waiting up to `wait` for them; `None` if it has said nothing yet.
    pub fn diagnostics(
        &mut self,
        file: &str,
        wait: Duration,
    ) -> Result<Option<Vec<Value>>, String> {
        let document = uri(&self.root.join(file));
        let until = Instant::now() + wait;
        loop {
            let mut left = until.saturating_duration_since(Instant::now());
            // Once something is said, only a short quiet is waited for.
            if self.found.contains_key(&document) {
                left = left.min(Duration::from_millis(400));
            }
            match self.next(left) {
                Some(message) => self.hear(message)?,
                None => break,
            }
            if Instant::now() >= until {
                break;
            }
        }
        Ok(self.found.get(&document).map(|list| {
            list.iter()
                .filter(|d| d["severity"].as_u64().unwrap_or(1) <= 2)
                .take(MAX_SHOWN)
                .map(|d| {
                    let (start, end) = (&d["range"]["start"], &d["range"]["end"]);
                    json!({
                        "line": start["line"].as_u64().unwrap_or(0) + 1,
                        "column": start["character"].as_u64().unwrap_or(0) + 1,
                        "end_line": end["line"].as_u64().unwrap_or(0) + 1,
                        "end_column": end["character"].as_u64().unwrap_or(0) + 1,
                        "warning": d["severity"] == 2,
                        "message": d["message"],
                    })
                })
                .collect()
        }))
    }
}

/// The few of a server's suggestions worth showing for what was typed, which
/// starts at column `word`.
fn offered(mut items: Vec<Value>, typed: &str, word: u64) -> Vec<Value> {
    let typed = typed.to_lowercase();
    let text = |item: &Value, key: &str| {
        item[key]
            .as_str()
            .or(item["label"].as_str())
            .unwrap_or_default()
            .to_string()
    };
    // A suggestion may also rewrite what is before the word, such as the dot:
    // its filter text then starts with that too.
    let back = |item: &Value| {
        let edit = &item["textEdit"];
        let range = if edit["range"].is_null() {
            &edit["replace"]
        } else {
            &edit["range"]
        };
        range["start"]["character"]
            .as_u64()
            .map_or(0, |start| word.saturating_sub(start))
    };
    items.retain(|i| {
        let filter = text(i, "filterText");
        let filter: String = filter.chars().skip(back(i) as usize).collect();
        filter.to_lowercase().starts_with(&typed)
    });
    items.sort_by_cached_key(|i| text(i, "sortText"));
    items
        .iter()
        .take(MAX_OFFERED)
        .map(|i| {
            let write = i["textEdit"]["newText"]
                .as_str()
                .or(i["insertText"].as_str())
                .or(i["label"].as_str());
            json!({"label": i["label"], "apply": write, "detail": i["detail"],
                   "kind": i["kind"], "back": back(i)})
        })
        .collect()
}

fn hover_text(contents: &Value) -> String {
    let text = match contents {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts.iter().map(hover_text).collect::<Vec<_>>().join("\n"),
        _ => contents["value"].as_str().unwrap_or_default().to_string(),
    };
    text.lines()
        .filter(|l| !l.starts_with("```"))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .chars()
        .take(1500)
        .collect()
}

/// The path in the project of a file address, if it is inside it.
/// One replacement: from line and column to line and column, in UTF-16 units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub start: (u64, u64),
    pub end: (u64, u64),
    pub text: String,
}

/// The changes a server asks for, all inside the project or not at all.
fn workspace_edit(root: &Path, edit: &Value) -> Result<Vec<(String, Vec<TextEdit>)>, String> {
    let mut all = Vec::new();
    let mut add = |address: &str, edits: &Value| -> Result<(), String> {
        let path = within(root, address).ok_or("the change reaches outside the project")?;
        let list = edits.as_array().into_iter().flatten().map(|e| {
            let point = |p: &Value| Some((p["line"].as_u64()?, p["character"].as_u64()?));
            Some(TextEdit {
                start: point(&e["range"]["start"])?,
                end: point(&e["range"]["end"])?,
                text: e["newText"].as_str()?.to_string(),
            })
        });
        let list: Option<Vec<TextEdit>> = list.collect();
        all.push((path, list.ok_or("the server's change could not be read")?));
        Ok(())
    };
    if let Some(changes) = edit["documentChanges"].as_array() {
        for change in changes {
            if !change["kind"].is_null() {
                return Err("this rename also moves files, which is not done here".into());
            }
            let address = change["textDocument"]["uri"].as_str().unwrap_or_default();
            add(address, &change["edits"])?;
        }
    } else {
        for (address, edits) in edit["changes"].as_object().into_iter().flatten() {
            add(address, edits)?;
        }
    }
    Ok(all)
}

/// `content` with the replacements made.
pub fn apply_edits(content: &str, edits: &[TextEdit]) -> Result<String, String> {
    let lines: Vec<usize> = std::iter::once(0)
        .chain(content.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let offset = |(line, column): (u64, u64)| -> Option<usize> {
        let start = *lines.get(line as usize)?;
        let mut units = 0;
        for (at, c) in content[start..].char_indices() {
            if units >= column || c == '\n' || c == '\r' {
                return Some(start + at);
            }
            units += c.len_utf16() as u64;
        }
        Some(content.len())
    };
    let mut ranges = Vec::new();
    for edit in edits {
        let (from, to) = offset(edit.start)
            .zip(offset(edit.end))
            .filter(|(from, to)| from <= to)
            .ok_or("the change does not fit the file")?;
        ranges.push((from, to, &edit.text));
    }
    ranges.sort_by_key(|(from, to, _)| (*from, *to));
    if ranges.windows(2).any(|pair| pair[0].1 > pair[1].0) {
        return Err("the changes overlap".into());
    }
    let mut out = content.to_string();
    for (from, to, text) in ranges.into_iter().rev() {
        out.replace_range(from..to, text);
    }
    Ok(out)
}

fn within(root: &Path, address: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = address.strip_prefix("file://")?.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let pair = [rest.next()?, rest.next()?];
        bytes.push(u8::from_str_radix(std::str::from_utf8(&pair).ok()?, 16).ok()?);
    }
    let mut path = String::from_utf8(bytes).ok()?;
    let mut top = plain(root).to_string_lossy().replace('\\', "/");
    if !top.starts_with('/') {
        top.insert(0, '/');
    }
    // Windows names are the same in either case.
    if cfg!(windows) {
        path.get(..top.len())?
            .eq_ignore_ascii_case(&top)
            .then_some(())?;
    } else {
        path.starts_with(&top).then_some(())?;
    }
    let inside = path.split_off(top.len());
    let inside = inside.strip_prefix('/')?;
    (!inside.split('/').any(|part| part == "..")).then(|| inside.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_come_back_to_paths_and_suggestions_are_narrowed() {
        let root = Path::new(if cfg!(windows) { r"C:\a b" } else { "/a b" });
        let inside = uri(&root.join("src/x y.js"));
        assert_eq!(within(root, &inside).as_deref(), Some("src/x y.js"));
        assert_eq!(within(root, "file:///etc/passwd"), None);
        let offered = offered(
            vec![
                json!({"label": "total", "sortText": "2"}),
                json!({"label": "toString", "sortText": "1", "insertText": "toString()"}),
                json!({"label": "sum"}),
            ],
            "to",
            0,
        );
        assert_eq!(offered[0]["apply"], "toString()");
        assert_eq!(offered[1]["label"], "total");
        assert_eq!(offered.len(), 2);
        let dotted = json!({"label": "age", "filterText": ".age",
            "textEdit": {"newText": ".age", "range": {"start": {"character": 4}}}});
        assert_eq!(super::offered(vec![dotted], "a", 5)[0]["back"], 1);
        assert_eq!(
            hover_text(&json!({"value": "```ts\nlet a: number\n```"})),
            "let a: number"
        );
    }
}

#[cfg(test)]
mod rename_tests {
    use super::*;

    #[test]
    fn edits_count_columns_as_the_protocol_does() {
        let edit = |line, from, to, text: &str| TextEdit {
            start: (line, from),
            end: (line, to),
            text: text.into(),
        };
        // The face takes two units.
        let out = apply_edits(
            "a = 1\r\n\"\u{1F600}\" + a\n",
            &[edit(1, 7, 8, "total"), edit(0, 0, 1, "total")],
        );
        assert_eq!(out.unwrap(), "total = 1\r\n\"\u{1F600}\" + total\n");
        assert!(apply_edits("ab", &[edit(0, 0, 2, "x"), edit(0, 1, 2, "y")]).is_err());
        assert!(apply_edits("ab", &[edit(5, 0, 1, "x")]).is_err());
    }
}
