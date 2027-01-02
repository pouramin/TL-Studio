//! What the person's settings are kept in: keys in the operating system's
//! keychain, the chosen provider in a config file, and conversations beside it:
//! not in the project, which may come from someone else.

use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tl_agent::catalog::default_servers;
use tl_agent::mcp::Server;
use tl_agent::providers::Provider;

const SERVICE: &str = "tlstudio";

/// `TL_CONFIG_DIR`, or the usual place for this system.
fn config_dir() -> Result<PathBuf, String> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if let Some(dir) = var("TL_CONFIG_DIR") {
        return Ok(dir);
    }
    let base = if cfg!(windows) {
        var("APPDATA")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))
    };
    base.map(|b| b.join("tlstudio"))
        .ok_or_else(|| "no home directory for settings".into())
}

/// Where checkpoints go: data, not settings, but beside them is simplest.
pub fn data_dir() -> Result<PathBuf, String> {
    config_dir()
}

/// Writes a file only this user can read.
pub fn write_private(path: &Path, content: &str) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(fail)?;
    }
    // A new file put in place of the old one: a link there is replaced, not
    // followed.
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let temporary = path.with_extension(format!("{}-{stamp}.tmp", std::process::id()));
    let mut file = options.open(&temporary).map_err(fail)?;
    let written = file
        .write_all(content.as_bytes())
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written.map_err(fail)
}

fn read_json(path: &Path) -> Value {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null)
}

fn entry(provider: &str) -> Option<keyring::Entry> {
    // Tests and machines without a keychain can skip it.
    if std::env::var_os("TL_NO_KEYCHAIN").is_some() {
        return None;
    }
    keyring::Entry::new(SERVICE, provider).ok()
}

fn keys_file() -> Result<PathBuf, String> {
    Ok(config_dir()?.join("keys.json"))
}

/// Keeps a key. Returns where, so the person can be told.
pub fn save_key(provider: &str, key: &str) -> Result<String, String> {
    if entry(provider).is_some_and(|e| e.set_password(key).is_ok()) {
        // A copy left in the file from before would be a second secret to lose.
        forget_in_file(provider)?;
        return Ok("the system keychain".into());
    }
    let path = keys_file()?;
    let mut keys = read_json(&path);
    if !keys.is_object() {
        keys = json!({});
    }
    keys[provider] = key.into();
    write_private(&path, &keys.to_string())?;
    Ok(format!(
        "{} (no keychain here, so it is NOT encrypted; only your user can read it)",
        path.display()
    ))
}

fn forget_in_file(provider: &str) -> Result<(), String> {
    let path = keys_file()?;
    let mut keys = read_json(&path);
    if keys
        .as_object_mut()
        .is_some_and(|k| k.remove(provider).is_some())
    {
        write_private(&path, &keys.to_string())?;
    }
    Ok(())
}

pub fn forget_key(provider: &str) -> Result<(), String> {
    if let Some(entry) = entry(provider) {
        // Fails when there is nothing to delete, which is fine.
        let _ = entry.delete_credential();
    }
    forget_in_file(provider)
}

/// The key for a provider: from the environment, else what `connect` kept.
pub fn key(provider: &Provider) -> Option<String> {
    let from_env = provider
        .key_env
        .as_ref()
        .and_then(|name| std::env::var(name).ok())
        .filter(|k| !k.is_empty());
    from_env
        .or_else(|| entry(&provider.id)?.get_password().ok())
        .or_else(|| {
            let keys = read_json(&keys_file().ok()?);
            keys[provider.id.as_str()].as_str().map(str::to_string)
        })
}

#[derive(Debug, Default)]
pub struct Defaults {
    pub provider: Option<String>,
    pub model: Option<String>,
}

pub fn defaults() -> Defaults {
    let config = config_dir().map(|d| read_json(&d.join("config.json")));
    let config = config.unwrap_or(Value::Null);
    let text = |key: &str| config[key].as_str().map(str::to_string);
    Defaults {
        provider: text("provider"),
        model: text("model"),
    }
}

pub fn save_defaults(defaults: &Defaults) -> Result<(), String> {
    let content = json!({"provider": defaults.provider, "model": defaults.model});
    write_private(&config_dir()?.join("config.json"), &content.to_string())
}

/// Providers the person added from those found, each with the address their
/// key was given to: a later database never changes where it goes.
pub fn load_added_providers() {
    let list = config_dir().map(|d| read_json(&d.join("providers.json")));
    if let Ok(list) = list
        && let Ok(added) = serde_json::from_value::<Vec<Provider>>(list)
    {
        tl_agent::providers::register(added);
    }
}

pub fn add_provider(provider: Provider) -> Result<(), String> {
    let path = config_dir()?.join("providers.json");
    let mut list: Vec<Provider> = serde_json::from_value(read_json(&path)).unwrap_or_default();
    if !list.iter().any(|p| p.id == provider.id) {
        list.push(provider.clone());
        let text = serde_json::to_string(&list).map_err(|e| e.to_string())?;
        write_private(&path, &text)?;
    }
    tl_agent::providers::register(vec![provider]);
    Ok(())
}

/// What was last read from the model database, and when.
pub fn offers_cache() -> Value {
    config_dir().map_or(Value::Null, |d| read_json(&d.join("offers.json")))
}

pub fn save_offers_cache(value: &Value) -> Result<(), String> {
    write_private(&config_dir()?.join("offers.json"), &value.to_string())
}

/// How each model did when tried here.
pub fn trials() -> Value {
    config_dir().map_or(Value::Null, |d| read_json(&d.join("trials.json")))
}

/// What each month has used, per tier of model.
pub fn spending() -> Value {
    config_dir().map_or(Value::Null, |d| read_json(&d.join("spending.json")))
}

pub fn save_spending(value: &Value) -> Result<(), String> {
    write_private(&config_dir()?.join("spending.json"), &value.to_string())
}

pub fn save_trials(value: &Value) -> Result<(), String> {
    write_private(&config_dir()?.join("trials.json"), &value.to_string())
}

/// What is remembered about one project.
pub fn project_dir(root: &Path) -> Result<PathBuf, String> {
    let key = tl_agent::checkpoint::project_key(root);
    Ok(config_dir()?.join("projects").join(key))
}

/// A conversation about a project.
pub struct Session {
    pub path: PathBuf,
    pub provider: String,
    pub model: String,
    pub history: Value,
}

fn sessions_dir(root: &Path) -> Result<PathBuf, String> {
    Ok(project_dir(root)?.join("sessions"))
}

pub fn new_session(root: &Path, provider: &str, model: &str) -> Result<Session, String> {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    Ok(Session {
        // Zero padded, so names sort by age.
        path: sessions_dir(root)?.join(format!("{millis:015}.json")),
        provider: provider.into(),
        model: model.into(),
        history: Value::Null,
    })
}

/// A chat of the page is named by when it began: digits only.
pub fn is_chat_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
}

fn new_chat_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    format!("{millis:015}")
}

/// The ids of the project's chats, oldest first.
fn chat_ids(root: &Path) -> Vec<String> {
    let mut ids: Vec<String> = sessions_dir(root)
        .ok()
        .and_then(|dir| fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let (id, kind) = name.split_once('.')?;
            (matches!(kind, "json" | "events") && is_chat_id(id)).then(|| id.to_string())
        })
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// The chat the page is on.
pub fn current_chat(root: &Path) -> Result<String, String> {
    let dir = project_dir(root)?;
    let marked = fs::read_to_string(dir.join("current")).unwrap_or_default();
    if is_chat_id(marked.trim()) {
        return Ok(marked.trim().into());
    }
    let id = chat_ids(root).pop().unwrap_or_else(new_chat_id);
    // From before there were several: the one conversation becomes this chat.
    let old = dir.join("chat.json");
    let events = chat_events_path(root, &id)?;
    if old.is_file() && !events.exists() {
        fs::create_dir_all(sessions_dir(root)?).map_err(|e| e.to_string())?;
        fs::rename(&old, &events).map_err(|e| e.to_string())?;
    }
    set_current_chat(root, &id)?;
    Ok(id)
}

pub fn set_current_chat(root: &Path, id: &str) -> Result<(), String> {
    write_private(&project_dir(root)?.join("current"), id)
}

/// Starts an empty chat and moves to it.
pub fn new_chat(root: &Path) -> Result<(), String> {
    set_current_chat(root, &new_chat_id())
}

pub fn delete_chat(root: &Path, id: &str) -> Result<(), String> {
    if !is_chat_id(id) {
        return Err("no such chat".into());
    }
    let dir = sessions_dir(root)?;
    for kind in ["json", "events", "title"] {
        let _ = fs::remove_file(dir.join(format!("{id}.{kind}")));
    }
    Ok(())
}

/// Where what the page showed of a chat is kept.
pub fn chat_events_path(root: &Path, id: &str) -> Result<PathBuf, String> {
    Ok(sessions_dir(root)?.join(format!("{id}.events")))
}

/// The commands the person let run without asking, in this project.
pub fn allowed(root: &Path) -> Vec<String> {
    let all = config_dir().map(|d| read_json(&d.join("permissions.json")));
    let list = all.ok().map(|v| v[&*root.to_string_lossy()].clone());
    list.and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

fn save_allowed(root: &Path, list: Vec<String>) -> Result<(), String> {
    let path = config_dir()?.join("permissions.json");
    let mut all = read_json(&path);
    if !all.is_object() {
        all = serde_json::json!({});
    }
    all[&*root.to_string_lossy()] = list.into();
    write_private(&path, &all.to_string())
}

pub fn allow(root: &Path, command: &str) -> Result<(), String> {
    let mut list = allowed(root);
    if !list.iter().any(|c| c == command) {
        list.push(command.to_string());
    }
    save_allowed(root, list)
}

pub fn forbid(root: &Path, command: &str) -> Result<(), String> {
    let mut list = allowed(root);
    list.retain(|c| c != command);
    save_allowed(root, list)
}

/// Gives a chat a name of the person's own.
pub fn name_chat(root: &Path, id: &str, title: &str) -> Result<(), String> {
    if !is_chat_id(id) {
        return Err("no such chat".into());
    }
    let title: String = title.trim().chars().take(60).collect();
    write_private(&sessions_dir(root)?.join(format!("{id}.title")), &title)
}

/// The chats, newest first, each named as the person did or by what was first
/// asked in it.
pub fn chats(root: &Path) -> Vec<(String, String)> {
    chat_ids(root)
        .into_iter()
        .rev()
        .map(|id| {
            let named = sessions_dir(root)
                .ok()
                .and_then(|d| fs::read_to_string(d.join(format!("{id}.title"))).ok());
            if let Some(title) = named.filter(|t| !t.is_empty()) {
                return (id, title);
            }
            let events = chat_events_path(root, &id).map_or(Value::Null, |p| read_json(&p));
            let title = events
                .as_array()
                .and_then(|all| all.iter().find(|e| e["t"] == "user"))
                .and_then(|e| e["text"].as_str())
                .unwrap_or_default()
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(60)
                .collect();
            (id, title)
        })
        .collect()
}

/// A new conversation to be kept under a chat of the page.
pub fn session_for(root: &Path, id: &str, provider: &str, model: &str) -> Result<Session, String> {
    Ok(Session {
        path: sessions_dir(root)?.join(format!("{id}.json")),
        provider: provider.into(),
        model: model.into(),
        history: Value::Null,
    })
}

/// The conversation of one chat, if it has one yet.
pub fn chat_session(root: &Path, id: &str) -> Result<Session, String> {
    read_session(sessions_dir(root)?.join(format!("{id}.json")))
}

pub fn last_session(root: &Path) -> Result<Session, String> {
    let path = fs::read_dir(sessions_dir(root)?)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .max()
        .ok_or("no saved conversation in this project")?;
    read_session(path)
}

fn read_session(path: PathBuf) -> Result<Session, String> {
    let saved = read_json(&path);
    let text = |key: &str| {
        saved[key]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| format!("{}: damaged", path.display()))
    };
    Ok(Session {
        provider: text("provider")?,
        model: text("model")?,
        history: saved["history"].clone(),
        path,
    })
}

pub fn save_session(session: &Session) -> Result<(), String> {
    let content = json!({"provider": session.provider, "model": session.model,
                         "history": session.history});
    write_private(&session.path, &content.to_string())
}

/// What the web page remembers: language, projects opened, where new ones go.
/// Codex's own folder here, apart from the person's usual one.
pub fn codex_home() -> Result<PathBuf, String> {
    Ok(config_dir()?.join("codex"))
}

pub fn web_settings() -> Value {
    let found = config_dir().map(|d| read_json(&d.join("web.json")));
    match found {
        Ok(value) if value.is_object() => value,
        _ => json!({}),
    }
}

pub fn save_web_settings(settings: &Value) -> Result<(), String> {
    write_private(&config_dir()?.join("web.json"), &settings.to_string())
}

/// Where projects made from the web page are put, unless set otherwise.
pub fn projects_dir() -> Result<PathBuf, String> {
    if let Some(dir) = web_settings()["projects_dir"].as_str() {
        return Ok(dir.into());
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .ok_or("no home directory")?;
    Ok(PathBuf::from(home).join("TLStudio-projects"))
}

/// What the person wrote into `tools.json`.
pub fn own_tools() -> Result<Vec<Server>, String> {
    let path = config_dir()?.join("tools.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(Vec::new());
    };
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn save_own_tools(tools: &[Server]) -> Result<(), String> {
    let text = serde_json::to_string_pretty(tools).map_err(|e| e.to_string())?;
    write_private(&config_dir()?.join("tools.json"), &text)
}

/// The outside tool servers: the built-in ones, replaced or added to by
/// `tools.json` in the configuration folder.
pub fn tool_servers() -> Result<Vec<Server>, String> {
    let mut servers = default_servers();
    let own = own_tools()?;
    servers.retain(|s| own.iter().all(|o| o.name != s.name));
    // An entry with no command only takes the built-in one away.
    servers.extend(own.into_iter().filter(|s| !s.command.is_empty()));
    Ok(servers)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn writing_replaces_a_link_instead_of_following_it() {
        let dir = std::env::temp_dir().join(format!("tl-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("victim"), "safe").unwrap();
        std::os::unix::fs::symlink(dir.join("victim"), dir.join("chat.json")).unwrap();
        write_private(&dir.join("chat.json"), "new").unwrap();
        assert_eq!(fs::read_to_string(dir.join("victim")).unwrap(), "safe");
        assert_eq!(fs::read_to_string(dir.join("chat.json")).unwrap(), "new");
        let _ = fs::remove_dir_all(&dir);
    }
}
