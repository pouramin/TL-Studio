//! The providers this build knows, read from `providers.json`, and the models
//! each one offers, asked from the provider itself.

use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Anthropic,
    Openai,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub protocol: Protocol,
    pub base_url: String,
    /// The environment variable that may hold the key. None: no key needed.
    pub key_env: Option<String>,
    /// Used when the person names no model.
    pub model: Option<String>,
}

pub fn all() -> Vec<Provider> {
    serde_json::from_str(include_str!("../providers.json")).expect("providers.json is valid")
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
    let mut ids: Vec<String> = listed(provider, key)
        .await?
        .iter()
        .filter_map(|m| m["id"].as_str().map(str::to_string))
        .collect();
    ids.sort();
    Ok(ids)
}

/// How many tokens `model` can hold at once, if the provider says.
pub async fn context_length(provider: &Provider, key: Option<&str>, model: &str) -> Option<u64> {
    let list = listed(provider, key).await.ok()?;
    let entry = list.iter().find(|m| m["id"] == model)?;
    ["context_length", "max_input_tokens", "context_window"]
        .iter()
        .find_map(|key| entry[key].as_u64())
}

async fn listed(provider: &Provider, key: Option<&str>) -> Result<Vec<Value>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let base = provider.base_url.trim_end_matches('/');
    let mut request = match provider.protocol {
        Protocol::Openai => client.get(format!("{base}/models")),
        Protocol::Anthropic => client
            .get(format!("{base}/v1/models?limit=1000"))
            .header("anthropic-version", "2023-06-01"),
    };
    if let Some(key) = key {
        request = match provider.protocol {
            Protocol::Openai => request.bearer_auth(key),
            Protocol::Anthropic => request.header("x-api-key", key),
        };
    }
    let response = request.send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("{base} answered {}", response.status()));
    }
    let body: Value = response.json().await.map_err(|e| e.to_string())?;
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
