//! Whether a newer release of this program exists. Asked only when the person
//! presses the button; nothing is downloaded or installed.

use serde_json::Value;
use std::time::Duration;

const RELEASES: &str = "https://api.github.com/repos/pouramin/TL-Studio/releases?per_page=100";
/// The tags of this program; others in the repository are the earlier one's.
const TAG: &str = "rust-v";

fn numbers(version: &str) -> Vec<u64> {
    let plain = version.split('-').next().unwrap_or_default();
    plain.split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

/// The newest published release above `current`: its version and its page.
fn newer(releases: &Value, current: &str) -> Option<(String, String)> {
    releases
        .as_array()?
        .iter()
        .filter(|r| r["draft"] != true)
        .filter_map(|r| {
            let version = r["tag_name"].as_str()?.strip_prefix(TAG)?;
            let page = r["html_url"].as_str()?;
            page.starts_with("https://github.com/")
                .then(|| (version.to_string(), page.to_string()))
        })
        .filter(|(version, _)| numbers(version) > numbers(current))
        .max_by_key(|(version, _)| numbers(version))
}

pub async fn check(current: &str) -> Result<Option<(String, String)>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("tl-studio")
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .get(RELEASES)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("GitHub answered {}", response.status()));
    }
    let releases: Value = response.json().await.map_err(|e| e.to_string())?;
    Ok(newer(&releases, current))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_newer_published_releases_of_this_program_count() {
        let release = |tag: &str, draft: bool| json!({"tag_name": tag, "draft": draft, "html_url": format!("https://github.com/x/{tag}")});
        let all = json!([
            release("v9.0.0", false),
            release("rust-v0.2.0", false),
            release("rust-v0.10.0", false),
            release("rust-v1.0.0", true),
        ]);
        assert_eq!(newer(&all, "0.2.0").unwrap().0, "0.10.0");
        assert_eq!(newer(&all, "0.10.0"), None);
    }
}
