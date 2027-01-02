//! The one request a sign-in through the browser needs from this program:
//! changing a code, or a refresh token, for a key.

use serde_json::Value;
use std::time::Duration;

/// Text made safe to put in a query or a form.
pub fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn query(fields: &[(&str, &str)]) -> String {
    let pairs: Vec<String> = fields
        .iter()
        .map(|(name, value)| format!("{name}={}", encode(value)))
        .collect();
    pairs.join("&")
}

/// Posts a form, or JSON when `json` is given, and returns the JSON answer.
pub async fn post(url: &str, form: &[(&str, &str)], json: Option<Value>) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let request = match json {
        Some(body) => client.post(url).json(&body),
        None => client
            .post(url)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(query(form)),
    };
    let response = request.send().await.map_err(|e| e.to_string())?;
    let status = response.status();
    if !status.is_success() {
        // The body may repeat what was sent.
        return Err(format!("the sign-in server answered {status}"));
    }
    response.json().await.map_err(|e| e.to_string())
}
