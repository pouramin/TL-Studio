//! What the person keeps: which commands may run without asking, names of
//! chats, how long a task may run, and opening a folder of theirs.

use super::files;
use crate::store;
use serde_json::{Value, json};
use std::path::Path;
use std::process::{Command, Stdio};
use tl_agent::Limits;

/// `remove` takes one remembered command away. Always answers with the list.
pub fn permissions(root: &Path, remove: &str) -> Result<Value, String> {
    if !remove.is_empty() {
        store::forbid(root, remove)?;
    }
    Ok(json!({"commands": store::allowed(root)}))
}

pub fn limits() -> Limits {
    let settings = store::web_settings();
    let default = Limits::default();
    let number = |name: &str| settings[name].as_str()?.parse::<u64>().ok();
    Limits {
        turns: number("turns").map_or(default.turns, |n| n as u32),
        tokens: number("tokens").unwrap_or(default.tokens),
    }
}

/// Shows where `path` is in the system's file manager.
pub fn reveal(root: &Path, path: &str) -> Result<(), String> {
    let full = if path.is_empty() {
        root.to_path_buf()
    } else {
        files::inside(root, path)?
    };
    let folder = if full.is_dir() {
        full.as_path()
    } else {
        full.parent().unwrap_or(root)
    };
    let opener = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = Command::new(opener)
        .arg(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{opener}: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}
