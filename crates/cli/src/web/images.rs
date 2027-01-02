//! Showing the model the pictures a message names, in the shape each protocol
//! takes them.

use super::files;
use base64::Engine;
use serde_json::{Value, json};
use std::path::Path;
use tl_agent::providers::Protocol;

const MAX_PICTURES: usize = 3;
const MAX_BYTES: u64 = 3_000_000;

pub struct Picture {
    kind: &'static str,
    data: String,
}

/// The attached pictures whose paths are written in `text`.
pub fn named_in(root: &Path, text: &str) -> Vec<Picture> {
    text.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|word| word.starts_with("attachments/"))
        .filter_map(|word| {
            let ext = word.rsplit('.').next()?.to_ascii_lowercase();
            let kind = match ext.as_str() {
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "webp" => "image/webp",
                "gif" => "image/gif",
                _ => return None,
            };
            let path = files::inside(root, word).ok()?;
            let small = std::fs::metadata(&path).ok()?.len() <= MAX_BYTES;
            let bytes = small.then(|| std::fs::read(path).ok()).flatten()?;
            let data = base64::engine::general_purpose::STANDARD.encode(bytes);
            Some(Picture { kind, data })
        })
        .take(MAX_PICTURES)
        .collect()
}

/// Puts the pictures into the last message of the person.
pub fn add(history: &mut Value, protocol: Protocol, pictures: &[Picture]) {
    let Some(message) = history
        .as_array_mut()
        .and_then(|all| all.iter_mut().rev().find(|m| m["role"] == "user"))
    else {
        return;
    };
    let mut parts = match message["content"].take() {
        Value::String(text) => vec![json!({"type": "text", "text": text})],
        Value::Array(parts) => parts,
        other => vec![other],
    };
    parts.extend(pictures.iter().map(|p| match protocol {
        Protocol::Openai | Protocol::Responses | Protocol::Gemini => json!({"type": "image_url",
            "image_url": {"url": format!("data:{};base64,{}", p.kind, p.data)}}),
        Protocol::Anthropic => json!({"type": "image",
            "source": {"type": "base64", "media_type": p.kind, "data": p.data}}),
    }));
    message["content"] = parts.into();
}

/// Takes every picture out of a history again.
pub fn remove(history: &mut Value) {
    for message in history.as_array_mut().into_iter().flatten() {
        if let Some(parts) = message["content"].as_array_mut() {
            parts.retain(|p| p["type"] != "image_url" && p["type"] != "image");
        }
    }
}

/// Whether an error says the model takes no pictures.
pub fn refused(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    ["image", "multimodal", "vision"]
        .iter()
        .any(|word| error.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_go_into_the_last_message_and_come_out_again() {
        let picture = [Picture {
            kind: "image/png",
            data: "aGk=".into(),
        }];
        let start = json!([{"role": "user", "content": "see attachments/a.png"}]);
        for protocol in [Protocol::Openai, Protocol::Anthropic] {
            let mut history = start.clone();
            add(&mut history, protocol, &picture);
            assert_eq!(history[0]["content"].as_array().unwrap().len(), 2);
            remove(&mut history);
            assert_eq!(history[0]["content"][0]["text"], "see attachments/a.png");
            assert_eq!(history[0]["content"].as_array().unwrap().len(), 1);
        }
    }
}
