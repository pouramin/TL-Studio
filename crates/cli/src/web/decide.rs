//! Asking a decision model how hard a task is, for routing: Laya, which runs on
//! this computer as a tool server, or TypeSafe's JEV service with the person's
//! own key. Without an answer the built-in rules decide.

use super::router::Tier;
use crate::store;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;
use tl_agent::mcp::Client;
use tl_agent::providers::{Protocol, Provider};

const JEV: &str = "https://api.typesafe.ai/v1/systemone";
/// The first answer of Laya may have to load, or download, its model.
const LAYA_LIMIT: Duration = Duration::from_secs(300);

/// Where the person's TypeSafe key is kept, beside those of model providers.
pub fn jev_account() -> Provider {
    Provider {
        id: "typesafe".into(),
        name: "TypeSafe".into(),
        protocol: Protocol::Openai,
        base_url: JEV.into(),
        key_env: Some("TYPESAFE_API_KEY".into()),
        model: None,
        key_url: None,
        free: None,
    }
}

/// The tier an answer of either one asks for. Difficulty runs from 0, simple, to
/// 3; a task where a mistake would do harm never goes to the free tier.
fn tier_of(answers: &Value) -> Result<Tier, String> {
    let difficulty = answers["difficulty"]["score"]
        .as_f64()
        .ok_or("the answer holds no difficulty")?;
    let sensitive = answers["is_sensitive"]["noul"].as_f64().unwrap_or(0.0) > 0.5;
    Ok(if difficulty >= 2.0 {
        Tier::Strong
    } else if difficulty >= 0.75 || sensitive {
        Tier::Cheap
    } else {
        Tier::Free
    })
}

async fn laya(task: &str, root: &Path) -> Result<Tier, String> {
    let servers = store::tool_servers()?;
    let server = servers
        .iter()
        .find(|s| s.name == "laya")
        .ok_or("add Laya among the agent's tools first")?;
    let mut client = Client::start(server, root).await?;
    let text = client
        .call(
            "laya_preset",
            json!({"preset": "model_router", "state": {"request": task}}),
        )
        .await?;
    let payload: Value =
        serde_json::from_str(&text).map_err(|_| "Laya did not answer with JSON".to_string())?;
    tier_of(&payload["answers"])
}

/// `by` is `laya` or `jev`.
pub fn tier(by: &str, task: &str, root: &Path) -> Result<Tier, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let task: String = task.chars().take(8000).collect();
    runtime.block_on(async {
        if by == "jev" {
            let key = store::key(&jev_account()).ok_or("no TypeSafe key is saved")?;
            tier_of(&tl_agent::jev::judge(&task, JEV, &key).await?)
        } else {
            tokio::time::timeout(LAYA_LIMIT, laya(&task, root))
                .await
                .map_err(|_| "Laya did not answer in time".to_string())?
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn difficulty_and_danger_choose_the_tier() {
        let answer = |score: f64, noul: f64| json!({"difficulty": {"score": score}, "is_sensitive": {"noul": noul}});
        assert_eq!(tier_of(&answer(0.2, 0.1)), Ok(Tier::Free));
        assert_eq!(tier_of(&answer(0.2, 0.9)), Ok(Tier::Cheap));
        assert_eq!(tier_of(&answer(2.4, 0.0)), Ok(Tier::Strong));
        assert!(tier_of(&json!({})).is_err());
    }
}
