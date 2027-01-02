//! The providers this build knows, read from `providers.json`, and the models
//! each one offers, asked from the provider itself.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::RwLock;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Anthropic,
    Openai,
    /// OpenAI's Responses API.
    Responses,
    /// Google's generateContent.
    Gemini,
    /// The Codex program, signed in with a ChatGPT account.
    Codex,
    /// The Claude Code program, signed in with a Claude account.
    ClaudeCode,
}

impl Protocol {
    /// Whether histories are kept as chat completions writes them, so that a
    /// conversation can move between such providers.
    pub fn chat_history(self) -> bool {
        self != Protocol::Anthropic
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub protocol: Protocol,
    pub base_url: String,
    /// The environment variable that may hold the key. None: no key needed.
    pub key_env: Option<String>,
    /// Used when the person names no model.
    pub model: Option<String>,
    /// The page where a key is made.
    #[serde(default)]
    pub key_url: Option<String>,
    /// `tier`: a free allowance; `local`: runs on this computer.
    #[serde(default)]
    pub free: Option<String>,
}

/// Providers the person added to those the build knows.
static ADDED: RwLock<Vec<Provider>> = RwLock::new(Vec::new());

fn built_in() -> Vec<Provider> {
    serde_json::from_str(include_str!("../providers.json")).expect("providers.json is valid")
}

/// Adds providers for this run. One the build knows is never replaced, and a
/// key goes only over `https`.
pub fn register(added: Vec<Provider>) {
    let known = built_in();
    let mut list = ADDED.write().expect("not poisoned");
    for provider in added {
        let taken = known.iter().chain(list.iter()).any(|p| p.id == provider.id);
        if !taken && provider.base_url.starts_with("https://") {
            list.push(provider);
        }
    }
}

pub fn all() -> Vec<Provider> {
    let mut all = built_in();
    all.extend(ADDED.read().expect("not poisoned").iter().cloned());
    all
}

pub fn find(id: &str) -> Result<Provider, String> {
    let known = all();
    let ids: Vec<&str> = known.iter().map(|p| p.id.as_str()).collect();
    known
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .ok_or_else(|| format!("unknown provider {id}; known: {}", ids.join(", ")))
}

/// The ids of the models a provider offers.
pub async fn models(provider: &Provider, key: Option<&str>) -> Result<Vec<String>, String> {
    Ok(priced_models(provider, key).await?.0)
}

/// The ids of the models, and those the provider itself prices at nothing.
pub async fn priced_models(
    provider: &Provider,
    key: Option<&str>,
) -> Result<(Vec<String>, Vec<String>), String> {
    let list = listed(provider, key).await?;
    let mut ids = Vec::new();
    let mut free = Vec::new();
    for model in &list {
        // Google writes its ids as `models/name`.
        let Some(id) = model["id"].as_str() else {
            continue;
        };
        let id = id.strip_prefix("models/").unwrap_or(id).to_string();
        let zero = |side: &str| model["pricing"][side].as_str() == Some("0");
        if zero("prompt") && zero("completion") {
            free.push(id.clone());
        }
        ids.push(id);
    }
    ids.sort();
    free.sort();
    Ok((ids, free))
}

/// How many tokens `model` can hold at once, if the provider says.
pub async fn context_length(provider: &Provider, key: Option<&str>, model: &str) -> Option<u64> {
    let list = listed(provider, key).await.ok()?;
    let entry = list.iter().find(|m| {
        m["id"]
            .as_str()
            .is_some_and(|id| id.strip_prefix("models/").unwrap_or(id) == model)
    })?;
    ["context_length", "max_input_tokens", "context_window"]
        .iter()
        .find_map(|key| entry[key].as_u64())
}

async fn listed(provider: &Provider, key: Option<&str>) -> Result<Vec<Value>, String> {
    // A program has no list to ask for; these are the names it takes.
    let names: &[&str] = match provider.protocol {
        Protocol::Codex => &["default"],
        Protocol::ClaudeCode => &["default", "haiku", "sonnet", "opus"],
        _ => &[],
    };
    if !names.is_empty() {
        return Ok(names
            .iter()
            .map(|id| serde_json::json!({"id": id}))
            .collect());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let base = provider.base_url.trim_end_matches('/');
    let mut request = match provider.protocol {
        Protocol::Codex | Protocol::ClaudeCode => return Ok(Vec::new()),
        Protocol::Openai | Protocol::Responses => client.get(format!("{base}/models")),
        Protocol::Gemini => client.get(format!("{base}/models?pageSize=1000")),
        Protocol::Anthropic => client
            .get(format!("{base}/v1/models?limit=1000"))
            .header("anthropic-version", "2023-06-01"),
    };
    if let Some(key) = key {
        request = match provider.protocol {
            Protocol::Codex | Protocol::ClaudeCode => request,
            Protocol::Openai | Protocol::Responses => request.bearer_auth(key),
            Protocol::Gemini => request.header("x-goog-api-key", key),
            Protocol::Anthropic => request.header("x-api-key", key),
        };
    }
    let response = request.send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("{base} answered {}", response.status()));
    }
    let body: Value = response.json().await.map_err(|e| e.to_string())?;
    if provider.protocol == Protocol::Gemini {
        // Named differently there.
        let list = body["models"].as_array().into_iter().flatten();
        return Ok(list
            .map(|m| serde_json::json!({"id": m["name"], "context_length": m["inputTokenLimit"]}))
            .collect());
    }
    Ok(body["data"].as_array().cloned().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_catalog_reads_and_keys_go_only_over_https_or_to_this_machine() {
        for p in super::all() {
            let local = p.base_url.starts_with("http://localhost");
            assert!(
                p.base_url.starts_with("https://") || (local && p.key_env.is_none()),
                "{}",
                p.id
            );
        }
        assert!(super::find("openrouter").is_ok() && super::find("nope").is_err());
    }
}
