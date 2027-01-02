//! The catalog of outside tool servers, as the person sees and changes it. What
//! they change is kept in `tools.json`; a server is started only when the model
//! asks for it and the person allows.

use crate::store;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use tl_agent::catalog::default_servers;
use tl_agent::lsp;
use tl_agent::mcp::Client;

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Servers worth offering that need something installed first, so they are only
/// added when asked for. Both run with `uvx`.
fn catalog() -> Value {
    json!([
        {"name": "graphify", "command": "uvx --from graphifyy[mcp] graphify-mcp graphify-out/graph.json",
         "env": "", "url": "https://github.com/Graphify-Labs/graphify"},
        {"name": "laya", "command": "uvx --from laya[mcp] laya-mcp-server",
         "env": "LAYA_PRELOAD=0", "url": "https://github.com/NandhaKishorM/laya"},
    ])
}

/// `NAME=value`, one to a line.
fn variables(text: &str) -> Result<BTreeMap<String, String>, String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            let (name, value) = line.split_once('=').ok_or("write each as NAME=value")?;
            let name = name.trim();
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return Err(format!("not a variable name: {name}"));
            }
            Ok((name.to_string(), value.trim().to_string()))
        })
        .collect()
}

/// Starts a server once and asks what it can do.
fn test(name: &str, root: Option<&Path>) -> Result<Value, String> {
    let servers = store::tool_servers()?;
    let server = servers
        .iter()
        .find(|s| s.name == name)
        .ok_or("turn the tool on first")?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let temp = std::env::temp_dir();
    let tools = runtime.block_on(async {
        let mut client = Client::start(server, root.unwrap_or(&temp)).await?;
        client.tools().await
    })?;
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    Ok(json!({"tested": {"name": name, "tools": names}}))
}

fn list() -> Result<Value, String> {
    let on = store::tool_servers()?;
    let own = store::own_tools()?;
    let built = default_servers();
    let mut all = built.clone();
    all.extend(
        own.iter()
            .filter(|o| !o.command.is_empty() && built.iter().all(|b| b.name != o.name))
            .cloned(),
    );
    let shown: Vec<Value> = all
        .iter()
        .map(|server| {
            let used = on.iter().find(|s| s.name == server.name);
            let now = used.unwrap_or(server);
            json!({"name": now.name, "description": now.description,
                "command": format!("{} {}", now.command, now.args.join(" ")).trim(),
                "on": used.is_some(),
                "builtin": built.iter().any(|b| b.name == now.name),
                "env": now.env.keys().collect::<Vec<_>>(),
                "installed": lsp::installed(&now.command).is_some()})
        })
        .collect();
    Ok(json!({"tools": shown, "catalog": catalog()}))
}

/// `add` a server, take an own one away (`remove`), or turn a built-in one
/// `off` or back `on`. Always answers with the list.
pub fn act(body: &Value, root: Option<&Path>) -> Result<Value, String> {
    let text = |value: &Value| value.as_str().unwrap_or_default().trim().to_string();
    let tried = text(&body["test"]);
    if !tried.is_empty() {
        return test(&tried, root);
    }
    let mut own = store::own_tools()?;
    let (add, remove) = (&body["add"], text(&body["remove"]));
    let (off, on) = (text(&body["off"]), text(&body["on"]));
    if add.is_object() {
        let name = text(&add["name"]);
        let line = text(&add["command"]);
        let mut words = line.split_whitespace();
        let command = words.next().ok_or("write the command that starts it")?;
        if !valid_name(&name) {
            return Err("the name may hold letters, digits, - and _".into());
        }
        own.retain(|s| s.name != name);
        own.push(tl_agent::mcp::Server {
            name,
            description: text(&add["description"]),
            command: command.into(),
            args: words.map(str::to_string).collect(),
            env: variables(&text(&add["env"]))?,
        });
    } else if !remove.is_empty() {
        own.retain(|s| s.name != remove);
    } else if !off.is_empty() {
        own.retain(|s| s.name != off);
        own.push(tl_agent::mcp::Server {
            name: off,
            description: String::new(),
            command: String::new(),
            args: Vec::new(),
            env: BTreeMap::new(),
        });
    } else if !on.is_empty() {
        own.retain(|s| s.name != on || !s.command.is_empty());
    } else {
        return list();
    }
    store::save_own_tools(&own)?;
    list()
}
