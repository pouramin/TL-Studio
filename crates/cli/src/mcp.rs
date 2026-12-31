//! A minimal Model Context Protocol server over stdio (one JSON object a line).

use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use tl_agent::tools::{Toolbox, specs};
use tl_memory::{Index, render};

const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const DEFAULT_LIMIT: u64 = 30;
const MAX_LIMIT: u64 = 200;
const MAX_DEPTH: u64 = 5;

/// `editor` adds `edit_lines`; without it the server only reads.
pub fn serve(
    index: &mut Index,
    editor: Option<&Toolbox>,
    input: impl BufRead,
    mut output: impl Write,
) -> io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(message) => handle(index, editor, &message),
            Err(_) => Some(error(Value::Null, -32700, "parse error")),
        };
        if let Some(reply) = reply {
            serde_json::to_writer(&mut output, &reply)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// Returns `None` for notifications, which get no reply.
fn handle(index: &mut Index, editor: Option<&Toolbox>, message: &Value) -> Option<Value> {
    let id = message.get("id")?.clone();
    let params = &message["params"];
    let result = match message["method"].as_str() {
        Some("initialize") => {
            let asked = params["protocolVersion"].as_str().unwrap_or("");
            let version = PROTOCOL_VERSIONS
                .iter()
                .find(|v| **v == asked)
                .unwrap_or(&PROTOCOL_VERSIONS[0]);
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "tl-memory", "version": env!("CARGO_PKG_VERSION")}
            })
        }
        Some("ping") => json!({}),
        Some("tools/list") => json!({"tools": tools(editor.is_some())}),
        Some("tools/call") => {
            let name = params["name"].as_str().unwrap_or("");
            let arguments = &params["arguments"];
            let outcome = match editor {
                Some(editor) if name == "edit_lines" => editor.apply_line_edits(arguments.clone()),
                _ => call(index, name, arguments),
            };
            let (text, is_error) = match outcome {
                Ok(text) => (text, false),
                Err(text) => (text, true),
            };
            json!({"content": [{"type": "text", "text": text}], "isError": is_error})
        }
        _ => return Some(error(id, -32601, "method not found")),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn tools(edits: bool) -> Value {
    let tool = |name: &str, description: &str, properties: Value, required: &str| {
        json!({
            "name": name,
            "description": description,
            "inputSchema": {"type": "object", "properties": properties, "required": [required]}
        })
    };
    let text = json!({"type": "string"});
    let number = json!({"type": "integer", "minimum": 1});
    let mut list = vec![
        tool(
            "find_symbol",
            "Find functions, classes and types by name: location and signature. Use before reading files.",
            json!({"query": text, "limit": number}),
            "query",
        ),
        tool(
            "outline",
            "List the symbols of one file (project-relative path) without reading its bodies.",
            json!({"path": text}),
            "path",
        ),
        tool(
            "callers",
            "Every call site of a function, with its source line; use instead of text search. depth > 1 also follows callers of callers, to see what a change may affect. Matched by name.",
            json!({"name": text, "depth": number, "limit": number}),
            "name",
        ),
    ];
    if edits {
        let edit = specs().into_iter().find(|s| s.name == "edit_lines");
        list.extend(edit.map(
            |s| json!({"name": s.name, "description": s.description, "inputSchema": s.schema}),
        ));
    }
    Value::Array(list)
}

fn call(index: &mut Index, name: &str, args: &Value) -> Result<String, String> {
    let text = |key: &str| {
        args[key]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("missing argument `{key}`"))
    };
    let limit = args["limit"]
        .as_u64()
        .unwrap_or(DEFAULT_LIMIT)
        .clamp(1, MAX_LIMIT) as usize;
    // Answers must reflect the files as they are now.
    index.refresh().map_err(|e| e.to_string())?;
    match name {
        "find_symbol" => {
            let found = index
                .find(text("query")?, limit)
                .map_err(|e| e.to_string())?;
            Ok(render::symbols(&found, "No symbol matches."))
        }
        "outline" => {
            let found = index.outline(text("path")?).map_err(|e| e.to_string())?;
            Ok(render::symbols(&found, "No symbols indexed for that path."))
        }
        "callers" => {
            let symbol = text("name")?;
            let depth = args["depth"].as_u64().unwrap_or(1).clamp(1, MAX_DEPTH) as usize;
            let result = index
                .callers(symbol, depth, limit)
                .map_err(|e| e.to_string())?;
            Ok(render::callers(symbol, &result))
        }
        _ => Err(format!("unknown tool `{name}`")),
    }
}
