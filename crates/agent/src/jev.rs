//! TypeSafe's JEV, a service that answers typed questions about a request. It
//! is asked only with the person's own key, and only when they chose it.

use serde_json::{Value, json};
use std::time::Duration;

/// The answers about how hard `task` is and whether a mistake would do harm.
pub async fn judge(task: &str, url: &str, key: &str) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let body = json!({"model": "jev-latest", "state": {"request": task}, "questions": {
        "difficulty": {"type": "score",
            "instructions": "Rate the reasoning difficulty of this coding request.",
            "criteria": ["Simple or routine", "Moderate", "Hard", "Very hard or multi-step"]},
        "is_sensitive": {"type": "noul",
            "instructions": "Could a mistake here have high impact or be impossible to undo?"}}});
    let response = client
        .post(url)
        .bearer_auth(key)
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("JEV answered {}", response.status()));
    }
    let mut answer: Value = response.json().await.map_err(|e| e.to_string())?;
    Ok(answer["answers"].take())
}
