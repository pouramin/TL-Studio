//! Trying models, and going on with another free one when a limit is reached.
//! Only a model known to cost nothing, or one the person tried here from a
//! provider with a free allowance, is ever switched to.

use super::offers;
use crate::agent::{Options, Setup, open_chat};
use crate::store;
use serde_json::{Value, json};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tl_agent::providers::{self, Protocol, Provider};
use tl_agent::trial;

const TRIAL_LIMIT: Duration = Duration::from_secs(120);
/// How many other models one task may move through.
pub const MAX_SWITCHES: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub provider: String,
    pub model: String,
}

/// Runs the trial task and remembers how it went.
pub fn test(provider: &Provider, model: &str) -> Result<Value, String> {
    let key = store::key(provider);
    if provider.key_env.is_some() && key.is_none() {
        return Err("connect this provider first".into());
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!("tl-try-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let started = Instant::now();
    let outcome = attempt(provider, model, key, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    let seconds = started.elapsed().as_secs_f64().round() as u64;
    let result = match outcome {
        Ok(tokens) => json!({"passed": true, "seconds": seconds, "tokens": tokens}),
        Err(why) => {
            let why: String = why.chars().take(300).collect();
            json!({"passed": false, "seconds": seconds, "reason": why})
        }
    };
    let mut all = store::trials();
    if !all.is_object() {
        all = json!({});
    }
    all[&provider.id][model] = result.clone();
    store::save_trials(&all)?;
    Ok(result)
}

fn attempt(
    provider: &Provider,
    model: &str,
    key: Option<String>,
    dir: &std::path::Path,
) -> Result<u64, String> {
    trial::prepare(dir)?;
    let setup = Setup {
        provider: provider.clone(),
        model: model.into(),
        key,
    };
    let mut chat = open_chat(&Options::default(), &setup, trial::TASK, false, false, "")?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(async {
        tokio::time::timeout(TRIAL_LIMIT, trial::trial(&mut chat, dir))
            .await
            .map_err(|_| "it took longer than two minutes".to_string())?
    })
}

/// Whether an error says this model cannot be used for now, so another might.
pub fn is_limit(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    [
        "answered 429",
        "answered 402",
        "per-day",
        "rate limit",
        "rate-limit",
        "quota",
        "insufficient credits",
    ]
    .iter()
    .any(|sign| error.contains(sign))
}

/// Models to go on with, best first: those tried here, then those known to be
/// free, of providers that are connected. Only providers that speak the same
/// protocol can take over a conversation.
pub fn backups(used: &[Pick]) -> Vec<Pick> {
    let trials = store::trials();
    let usable: Vec<Provider> = providers::all()
        .into_iter()
        .filter(|p| p.protocol == Protocol::Openai)
        .filter(|p| p.key_env.is_none() || store::key(p).is_some())
        .collect();
    let mut tried = Vec::new();
    let mut free = Vec::new();
    for provider in &usable {
        let known = offers::free_models(&provider.id);
        let allowance = matches!(provider.free.as_deref(), Some("tier" | "local"));
        for (model, result) in trials[&provider.id].as_object().into_iter().flatten() {
            let costs_nothing = known.contains(model) || model.ends_with(":free");
            if result["passed"] == true && (allowance || costs_nothing) {
                tried.push((
                    result["seconds"].as_u64().unwrap_or(u64::MAX),
                    Pick {
                        provider: provider.id.clone(),
                        model: model.clone(),
                    },
                ));
            }
        }
        // A local server is only known to be running if it was tried.
        if provider.free.as_deref() != Some("local") {
            free.extend(
                known
                    .into_iter()
                    .filter(|m| trials[&provider.id][m]["passed"] != false)
                    .take(2)
                    .map(|model| Pick {
                        provider: provider.id.clone(),
                        model,
                    }),
            );
        }
    }
    tried.sort_by_key(|(seconds, _)| *seconds);
    let mut all: Vec<Pick> = Vec::new();
    for pick in tried.into_iter().map(|(_, p)| p).chain(free) {
        if !used.contains(&pick) && !all.contains(&pick) {
            all.push(pick);
        }
    }
    all
}

/// A history one server made, made fit for another: its private fields go.
pub fn portable(history: &mut Value) {
    for message in history.as_array_mut().into_iter().flatten() {
        if let Some(fields) = message.as_object_mut() {
            fields.retain(|name, _| {
                matches!(
                    name.as_str(),
                    "role" | "content" | "tool_calls" | "tool_call_id"
                )
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_are_told_from_other_errors_and_histories_are_cleaned() {
        assert!(is_limit(
            "https://x/chat answered 429 Too Many Requests: slow"
        ));
        assert!(is_limit("Rate limit exceeded: free-models-per-day"));
        assert!(!is_limit(
            "https://x/chat answered 401 Unauthorized: bad key"
        ));
        let mut history = json!([{"role": "assistant", "content": "a", "reasoning_details": []}]);
        portable(&mut history);
        assert_eq!(history, json!([{"role": "assistant", "content": "a"}]));
    }
}
