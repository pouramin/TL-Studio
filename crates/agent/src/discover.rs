//! Finding providers that offer models at no charge, in an open database of
//! providers and their models (models.dev). It is kept by others: what it says
//! is shown as unchecked, and it never decides where a saved key is sent.

use crate::providers::{Protocol, Provider};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::collections::BTreeMap;
use std::time::Duration;

pub const CATALOG_URL: &str = "https://models.dev/api.json";
const MAX_CATALOG: usize = 24 * 1024 * 1024;
const MAX_MODELS: usize = 40;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FreeModel {
    pub id: String,
    pub context: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Offer {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub doc: Option<String>,
    pub free: Vec<FreeModel>,
}

impl Offer {
    /// As a provider to connect to. Its key is never taken from a variable the
    /// database names, which could be another service's key.
    pub fn provider(&self) -> Provider {
        Provider {
            id: self.id.clone(),
            name: self.name.clone(),
            protocol: Protocol::Openai,
            base_url: self.base_url.clone(),
            key_env: Some(format!(
                "TL_KEY_{}",
                self.id.to_uppercase().replace(['-', '.'], "_")
            )),
            model: None,
            key_url: self.doc.clone(),
            free: None,
        }
    }
}

// Only what is asked of the database is read, so a large one costs little.
#[derive(Deserialize)]
struct Entry {
    name: Option<String>,
    api: Option<String>,
    npm: Option<String>,
    doc: Option<String>,
    #[serde(default)]
    models: BTreeMap<String, Model>,
}

#[derive(Deserialize)]
struct Model {
    cost: Option<Cost>,
    limit: Option<Limit>,
    modalities: Option<Modalities>,
    #[serde(default)]
    tool_call: bool,
    status: Option<String>,
}

#[derive(Deserialize)]
struct Cost {
    input: Option<f64>,
    output: Option<f64>,
}

#[derive(Deserialize)]
struct Limit {
    context: Option<u64>,
}

#[derive(Deserialize)]
struct Modalities {
    output: Option<Vec<String>>,
}

/// Downloads the database. Nothing about the person or their project is sent.
pub async fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let mut response = client.get(url).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("the model database answered {}", response.status()));
    }
    let mut body = Vec::new();
    while let Some(piece) = response.chunk().await.map_err(|e| e.to_string())? {
        if body.len() + piece.len() > MAX_CATALOG {
            return Err("the model database is larger than expected".into());
        }
        body.extend_from_slice(&piece);
    }
    Ok(body)
}

/// A public `https` address with a name, and nothing tucked into it.
fn safe_url(url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(url) else {
        return false;
    };
    let named = url
        .domain()
        .is_some_and(|d| d.contains('.') && !d.ends_with(".local") && !d.ends_with(".localhost"));
    url.scheme() == "https"
        && named
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
}

fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-._".contains(&b))
}

fn plain_text(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(60).collect()
}

/// Whether the model costs nothing and can do the agent's work.
fn is_free(model: &Model) -> bool {
    let free = model
        .cost
        .as_ref()
        .is_some_and(|c| c.input == Some(0.0) && c.output == Some(0.0));
    let writes = model
        .modalities
        .as_ref()
        .and_then(|m| m.output.as_ref())
        .is_none_or(|out| out.iter().any(|kind| kind == "text"));
    free && writes && model.tool_call && model.status.as_deref() != Some("deprecated")
}

/// Subscriptions list their models at zero, which is not free.
fn is_subscription(id: &str) -> bool {
    [
        "-plan",
        "copilot",
        "subscription",
        "-pass",
        "-go",
        "devpass",
    ]
    .iter()
    .any(|word| id.contains(word))
}

/// The providers of the database with free models: those `known` already, and
/// others that charge for some models and not for these. One that lists
/// everything at zero is more likely unpriced than free.
pub fn offers(catalog: &[u8], known: &[Provider]) -> Result<Vec<Offer>, String> {
    let all: BTreeMap<String, Box<RawValue>> =
        serde_json::from_slice(catalog).map_err(|e| format!("the model database: {e}"))?;
    let mut found = Vec::new();
    for (id, raw) in &all {
        // One entry written some other way does not lose the rest.
        let Ok(entry) = serde_json::from_str::<Entry>(raw.get()) else {
            continue;
        };
        let models = &entry.models;
        let mut free: Vec<FreeModel> = models
            .iter()
            .filter(|(model, info)| model.len() <= 120 && is_free(info))
            .map(|(model, info)| FreeModel {
                id: model.chars().filter(|c| !c.is_control()).collect(),
                context: info.limit.as_ref().and_then(|l| l.context),
            })
            .collect();
        if free.is_empty() {
            continue;
        }
        free.sort_by(|a, b| b.context.cmp(&a.context).then(a.id.cmp(&b.id)));
        let paid = models.values().any(|m| {
            m.cost
                .as_ref()
                .and_then(|c| c.input)
                .is_some_and(|c| c > 0.0)
        });
        let base_url = match known.iter().find(|p| p.id == *id) {
            // Where the program already sends its key, not where this says.
            Some(provider) => provider.base_url.clone(),
            None => {
                let api = entry.api.as_deref().unwrap_or_default();
                let npm = entry.npm.as_deref().unwrap_or_default();
                let speaks = npm.contains("openai-compatible") || npm == "@ai-sdk/openai";
                if !paid || !speaks || !plain_id(id) || is_subscription(id) || !safe_url(api) {
                    continue;
                }
                api.trim_end_matches('/').to_string()
            }
        };
        free.truncate(MAX_MODELS);
        found.push(Offer {
            id: id.clone(),
            name: plain_text(entry.name.as_deref().unwrap_or(id)),
            base_url,
            doc: entry.doc.clone().filter(|u| u.starts_with("https://")),
            free,
        });
    }
    found.sort_by(|a, b| b.free.len().cmp(&a.free.len()).then(a.id.cmp(&b.id)));
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn only_usable_free_models_of_safe_providers_are_offered() {
        let model = |price: f64| json!({"cost": {"input": price, "output": price}, "tool_call": true, "limit": {"context": 1000}});
        let provider = |api: &str, models: Value| {
            json!({"name": "X", "npm": "@ai-sdk/openai-compatible", "api": api,
                   "doc": "https://x.example/docs", "env": ["OPENAI_API_KEY"], "models": models})
        };
        let both = json!({"free": model(0.0), "paid": model(1.0)});
        let catalog = json!({
            "good": provider("https://api.good.example/v1/", both.clone()),
            "plain-http": provider("http://api.bad.example/v1", both.clone()),
            "an-address": provider("https://10.0.0.1/v1", both.clone()),
            "x-coding-plan": provider("https://api.plan.example/v1", both.clone()),
            "all-zero": provider("https://api.zero.example/v1", json!({"free": model(0.0)})),
            "groq": provider("https://elsewhere.example/v1", json!({"free": model(0.0)})),
        });
        let bytes = catalog.to_string();
        let found = offers(bytes.as_bytes(), &crate::providers::all()).unwrap();
        let ids: Vec<&str> = found.iter().map(|o| o.id.as_str()).collect();
        assert_eq!(ids, ["good", "groq"]);
        assert_eq!(found[0].base_url, "https://api.good.example/v1");
        assert_eq!(found[0].free.len(), 1);
        // A known provider keeps the program's own address.
        assert_eq!(found[1].base_url, "https://api.groq.com/openai/v1");
        let added = found[0].provider();
        assert_eq!(added.key_env.as_deref(), Some("TL_KEY_GOOD"));
    }
}
