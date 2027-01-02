//! What the editor knows about the code: suggestions, the meaning of a name
//! and where it is defined. From a language server when the person has one
//! installed, and otherwise from the program's own index of the project.

use super::{Shared, files};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;
use tl_agent::{lsp, sandbox};

/// Servers are large; more than this many are not kept.
const MAX_SERVERS: usize = 2;
const LOOK: Duration = Duration::from_millis(2500);

#[derive(Default)]
pub struct Servers {
    /// By command; `None` if it could not be used, so it is not tried again.
    running: HashMap<&'static str, Option<lsp::Session>>,
    /// Those the person allowed to run with nothing to confine them.
    allowed: HashSet<String>,
}

impl Servers {
    pub fn clear(&mut self) {
        self.running.clear();
        self.allowed.clear();
    }

    /// The server for a file, started if need be. `Err` says why there is none.
    fn get(&mut self, root: &Path, path: &str) -> Result<&mut lsp::Session, Value> {
        let none = || json!({});
        let server = lsp::editor_server_for(path).ok_or_else(none)?;
        let found = self.running.get_mut(server.command);
        let dead = found.and_then(Option::as_mut).is_some_and(|s| !s.alive());
        if dead {
            self.running.remove(server.command);
        }
        if !self.running.contains_key(server.command) {
            let Some(program) = lsp::installed(server.command) else {
                return Err(json!({"install": server.install}));
            };
            let confined = sandbox::available(root);
            if !confined && !self.allowed.contains(server.command) {
                return Err(json!({"ask": server.command}));
            }
            if self.running.len() >= MAX_SERVERS {
                self.running.clear();
            }
            let started = lsp::Session::start(&program, server.args, root, confined).ok();
            self.running.insert(server.command, started);
        }
        self.running
            .get_mut(server.command)
            .and_then(Option::as_mut)
            .ok_or_else(|| json!({"failed": server.command}))
    }
}

struct Place {
    path: String,
    content: String,
    line: u64,
    column: u64,
    word: String,
}

impl Place {
    fn of(body: &Value) -> Self {
        let text = |key: &str| body[key].as_str().unwrap_or_default().to_string();
        Self {
            path: text("path"),
            content: text("content"),
            line: body["line"].as_u64().unwrap_or(0),
            column: body["column"].as_u64().unwrap_or(0),
            word: text("word"),
        }
    }
}

/// Symbols of the project whose name has `word` in it.
fn indexed(root: &Path, word: &str) -> Vec<tl_memory::Symbol> {
    if word.is_empty() {
        return Vec::new();
    }
    let found = tl_memory::Index::open(root).and_then(|mut index| {
        index.refresh()?;
        index.find(word, 60)
    });
    found.unwrap_or_default()
}

pub(super) fn act(
    shared: &Shared,
    root: &Path,
    action: &str,
    body: &Value,
) -> Result<Value, String> {
    let mut servers = shared.servers.lock().expect("not poisoned");
    if action == "allow" {
        if let Some(command) = body["command"].as_str() {
            servers.allowed.insert(command.to_string());
        }
        return Ok(json!({}));
    }
    let place = Place::of(body);
    files::inside(root, &place.path)?;
    let language = lsp::editor_server_for(&place.path).map_or("", |s| s.language);
    // The server if there is one and it takes what is in the editor.
    let server = servers.get(root, &place.path).and_then(|s| {
        s.sync(&place.path, language, &place.content)
            .map_err(|e| json!({"failed": e}))?;
        Ok(s)
    });
    let (line, column) = (place.line, place.column);
    match action {
        "open" => Ok(match server {
            Ok(_) => json!({"server": lsp::editor_server_for(&place.path).map(|s| s.command)}),
            Err(why) => why,
        }),
        "diagnostics" => {
            let found = server
                .ok()
                .and_then(|s| s.diagnostics(&place.path, LOOK).ok().flatten());
            Ok(json!({"diagnostics": found}))
        }
        "complete" => {
            let mut items = server
                .ok()
                .and_then(|s| s.complete(&place.path, line, column, &place.word).ok())
                .unwrap_or_default();
            // A name after a dot belongs to something the index does not know.
            if items.is_empty() && body["member"] != true && place.word.chars().count() >= 2 {
                let mut seen = HashSet::new();
                items = indexed(root, &place.word)
                    .into_iter()
                    .filter(|s| s.name.starts_with(&place.word) && seen.insert(s.name.clone()))
                    .map(|s| json!({"label": s.name, "detail": s.path, "info": s.signature}))
                    .collect();
            }
            Ok(json!({"items": items}))
        }
        "hover" => {
            let mut text = server
                .ok()
                .and_then(|s| s.hover(&place.path, line, column).ok())
                .unwrap_or_default();
            if text.is_empty() {
                let lines: Vec<String> = indexed(root, &place.word)
                    .into_iter()
                    .filter(|s| s.name == place.word)
                    .take(4)
                    .map(|s| format!("{}\n  {}:{}", s.signature, s.path, s.line))
                    .collect();
                text = lines.join("\n");
            }
            Ok(json!({"text": text}))
        }
        "definition" => {
            let mut places: Vec<Value> = server
                .ok()
                .and_then(|s| s.definition(&place.path, line, column).ok())
                .unwrap_or_default()
                .into_iter()
                .map(|(path, line, column)| json!({"path": path, "line": line + 1, "column": column + 1}))
                .collect();
            if places.is_empty() {
                places = indexed(root, &place.word)
                    .into_iter()
                    .filter(|s| s.name == place.word)
                    .map(|s| json!({"path": s.path, "line": s.line, "column": 1, "text": s.signature}))
                    .collect();
            }
            Ok(json!({"places": places}))
        }
        "rename" => {
            let new = body["newName"].as_str().unwrap_or_default().trim();
            if new.is_empty() || new.chars().any(|c| c.is_whitespace() || c.is_control()) {
                return Err("that is not a name".into());
            }
            let Ok(server) = server else {
                // Without a server the page offers search and replace.
                return Ok(json!({"unsupported": true}));
            };
            let changes = server.rename(&place.path, line, column, new)?;
            // Every file is worked out before any is written.
            let mut done = Vec::new();
            for (path, edits) in changes {
                let full = files::inside(root, &path)?;
                let old = std::fs::read_to_string(&full).map_err(|e| format!("{path}: {e}"))?;
                done.push((path, lsp::apply_edits(&old, &edits)?));
            }
            for (path, content) in &done {
                files::write(root, path, content, None)?;
            }
            let paths: Vec<&String> = done.iter().map(|(path, _)| path).collect();
            Ok(json!({"files": paths}))
        }
        _ => Err("unknown request".into()),
    }
}
