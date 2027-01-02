//! The catalog of outside tool servers, as the person sees and changes it. What
//! they change is kept in `tools.json`; a server is started only when the model
//! asks for it and the person allows.

use crate::store;
use serde_json::{Value, json};
use tl_agent::catalog::default_servers;
use tl_agent::lsp;

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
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
                "installed": lsp::installed(&now.command).is_some()})
        })
        .collect();
    Ok(json!({"tools": shown}))
}

/// `add` a server, take an own one away (`remove`), or turn a built-in one
/// `off` or back `on`. Always answers with the list.
pub fn act(body: &Value) -> Result<Value, String> {
    let text = |value: &Value| value.as_str().unwrap_or_default().trim().to_string();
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
        });
    } else if !on.is_empty() {
        own.retain(|s| s.name != on || !s.command.is_empty());
    } else {
        return list();
    }
    store::save_own_tools(&own)?;
    list()
}
