//! Signing in with an account instead of pasting a key. ChatGPT and Claude are
//! signed in by their own programs; OpenRouter, Hugging Face and Google through
//! the browser (authorization code with PKCE), coming back to this server.

use crate::store;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tl_agent::oauth::{post, query};
use tl_agent::openai_api::cli;

const EXPIRES: Duration = Duration::from_secs(600);
/// The client metadata TL Studio publishes for Hugging Face. Its registered
/// return address fixes the path below.
const HUGGINGFACE_CLIENT: &str = "https://pouramin.dev/.well-known/oauth-cimd";
const GOOGLE_TOKEN: &str = "https://oauth2.googleapis.com/token";

/// A sign-in the browser has not come back from.
struct Pending {
    id: String,
    verifier: String,
    redirect: String,
    since: Instant,
}

static PENDING: Mutex<Option<HashMap<String, Pending>>> = Mutex::new(None);

fn path_of(id: &str) -> String {
    format!("/local/provider-accounts/{id}/oauth/callback")
}

fn random(bytes: usize) -> Result<String, String> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer).map_err(|e| e.to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(buffer))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// What is remembered about accounts; never a secret.
fn noted(id: &str) -> Value {
    store::web_settings()["accounts"][id].clone()
}

fn note(id: &str, value: Value) -> Result<(), String> {
    let mut settings = store::web_settings();
    if !settings["accounts"].is_object() {
        settings["accounts"] = json!({});
    }
    settings["accounts"][id] = value;
    store::save_web_settings(&settings)
}

pub fn connected(id: &str) -> bool {
    noted(id)["connected"] == true
}

/// The Google Cloud project requests of a Google account are counted against.
pub fn google_project() -> Option<String> {
    noted("gemini-account")["project"]
        .as_str()
        .map(str::to_string)
}

fn run<T>(work: impl Future<Output = T>) -> Result<T, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    Ok(runtime.block_on(work))
}

/// Asks the program whether it is signed in, and remembers the answer.
fn check_program(id: &str) -> Result<bool, String> {
    let (program, args): (&str, &[&str]) = match id {
        "chatgpt" => ("codex", &["login", "status"]),
        _ => ("claude", &["auth", "status"]),
    };
    let output = run(async {
        let mut command = cli::command(program, Some(&store::codex_home()?))?;
        command.args(args).stdin(Stdio::null());
        tokio::time::timeout(Duration::from_secs(90), command.output())
            .await
            .map_err(|_| format!("{program} did not answer"))?
            .map_err(|e| format!("{program}: {e}"))
    })??;
    let yes = output.status.success()
        && (program == "codex"
            || serde_json::from_slice::<Value>(&output.stdout)
                .is_ok_and(|v| v["loggedIn"] == true));
    note(id, json!({"connected": yes}))?;
    Ok(yes)
}

/// Starts the program's own sign-in, which opens the browser itself.
fn sign_in_program(id: &str) -> Result<(), String> {
    let (program, args): (&str, &[&str]) = match id {
        "chatgpt" => ("codex", &["login"]),
        _ => ("claude", &["auth", "login"]),
    };
    let home = store::codex_home()?;
    // A program that is not there is reported now, not from the thread.
    cli::command(program, Some(&home))?;
    let id = id.to_string();
    std::thread::spawn(move || {
        let done = run(async {
            let mut command = cli::command(program, Some(&home))?;
            command
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            tokio::time::timeout(EXPIRES, command.status())
                .await
                .map_err(|_| "the sign-in took too long".to_string())?
                .map_err(|e| e.to_string())
        });
        if done.is_ok_and(|s| s.is_ok_and(|s| s.success())) {
            let _ = check_program(&id);
        }
    });
    Ok(())
}

/// The page of the service the person signs in on.
fn authorize(id: &str, port: u16, body: &Value) -> Result<String, String> {
    let text = |name: &str| body[name].as_str().unwrap_or_default().trim().to_string();
    let state = random(24)?;
    let verifier = random(48)?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let redirect = format!("http://127.0.0.1:{port}{}", path_of(id));
    let pkce = [
        ("code_challenge", challenge.as_str()),
        ("code_challenge_method", "S256"),
    ];
    let url = match id {
        "openrouter" => {
            // The state travels inside the return address.
            let back = format!("{redirect}?state={state}");
            let mut fields = vec![("callback_url", back.as_str())];
            fields.extend(pkce);
            format!("https://openrouter.ai/auth?{}", query(&fields))
        }
        "huggingface" => {
            let client = std::env::var("TL_STUDIO_HUGGINGFACE_CLIENT_ID")
                .unwrap_or_else(|_| HUGGINGFACE_CLIENT.into());
            let mut fields = vec![
                ("client_id", client.as_str()),
                ("redirect_uri", redirect.as_str()),
                ("response_type", "code"),
                ("scope", "openid profile inference-api"),
                ("state", state.as_str()),
            ];
            fields.extend(pkce);
            format!("https://huggingface.co/oauth/authorize?{}", query(&fields))
        }
        "gemini-account" => {
            let (client, secret, project) = (text("client"), text("secret"), text("project"));
            if client.is_empty() || project.is_empty() {
                return Err("write your Google OAuth client id and project id".into());
            }
            if !secret.is_empty() {
                store::save_key("google-oauth-secret", &secret)?;
            }
            note(id, json!({"client": client, "project": project}))?;
            let mut fields = vec![
                ("client_id", client.as_str()),
                ("redirect_uri", redirect.as_str()),
                ("response_type", "code"),
                (
                    "scope",
                    "https://www.googleapis.com/auth/generative-language.retriever",
                ),
                ("state", state.as_str()),
                ("access_type", "offline"),
                ("prompt", "consent"),
            ];
            fields.extend(pkce);
            format!(
                "https://accounts.google.com/o/oauth2/v2/auth?{}",
                query(&fields)
            )
        }
        _ => return Err("unknown account".into()),
    };
    let mut all = PENDING.lock().expect("not poisoned");
    let all = all.get_or_insert_with(HashMap::new);
    all.retain(|_, p| p.since.elapsed() < EXPIRES);
    all.insert(
        state,
        Pending {
            id: id.into(),
            verifier,
            redirect,
            since: Instant::now(),
        },
    );
    Ok(url)
}

fn secret(account: &str) -> Option<String> {
    let mut provider = super::decide::jev_account();
    provider.id = account.into();
    provider.key_env = None;
    store::key(&provider)
}

/// Keeps what a token endpoint gave.
fn keep(id: &str, answer: &Value) -> Result<(), String> {
    let token = answer["access_token"]
        .as_str()
        .ok_or("no token came back")?;
    store::save_key(id, token)?;
    if let Some(refresh) = answer["refresh_token"].as_str() {
        store::save_key(&format!("{id}-refresh"), refresh)?;
    }
    let mut known = noted(id);
    if !known.is_object() {
        known = json!({});
    }
    known["connected"] = true.into();
    known["until"] = answer["expires_in"]
        .as_u64()
        .map_or(Value::Null, |s| (now() + s).into());
    note(id, known)
}

fn exchange(pending: &Pending, code: &str) -> Result<(), String> {
    let id = pending.id.as_str();
    let verifier = pending.verifier.as_str();
    if id == "openrouter" {
        let body = json!({"code": code, "code_verifier": verifier,
            "code_challenge_method": "S256"});
        let answer = run(post(
            "https://openrouter.ai/api/v1/auth/keys",
            &[],
            Some(body),
        ))??;
        let key = answer["key"].as_str().ok_or("no key came back")?;
        store::save_key("openrouter", key)?;
        return note(id, json!({"connected": true}));
    }
    let client = match id {
        "huggingface" => std::env::var("TL_STUDIO_HUGGINGFACE_CLIENT_ID")
            .unwrap_or_else(|_| HUGGINGFACE_CLIENT.into()),
        _ => noted(id)["client"].as_str().unwrap_or_default().to_string(),
    };
    let secret = (id == "gemini-account")
        .then(|| secret("google-oauth-secret"))
        .flatten();
    let mut form = vec![
        ("grant_type", "authorization_code"),
        ("client_id", client.as_str()),
        ("code", code),
        ("code_verifier", verifier),
        ("redirect_uri", pending.redirect.as_str()),
    ];
    if let Some(secret) = &secret {
        form.push(("client_secret", secret));
    }
    let url = match id {
        "huggingface" => "https://huggingface.co/oauth/token",
        _ => GOOGLE_TOKEN,
    };
    keep(id, &run(post(url, &form, None))??)
}

/// Gets a new token for a Google account whose token is about to run out.
pub fn refresh(id: &str) -> Result<(), String> {
    let known = noted(id);
    if id != "gemini-account" || known["until"].as_u64().is_none_or(|u| u > now() + 60) {
        return Ok(());
    }
    let token = secret(&format!("{id}-refresh")).ok_or("sign in to Google again")?;
    let client = known["client"].as_str().unwrap_or_default();
    let mut form = vec![
        ("grant_type", "refresh_token"),
        ("client_id", client),
        ("refresh_token", token.as_str()),
    ];
    let secret = secret("google-oauth-secret");
    if let Some(secret) = &secret {
        form.push(("client_secret", secret));
    }
    keep(id, &run(post(GOOGLE_TOKEN, &form, None))??)
}

/// The browser coming back. The state, made here and never shown elsewhere,
/// is what lets it in. Returns the words to show.
pub fn callback(url: &str) -> Option<String> {
    let (path, query) = url.split_once('?')?;
    let id = path
        .strip_prefix("/local/provider-accounts/")?
        .strip_suffix("/oauth/callback")?;
    // Codes and states here are plain letters, digits and `%` escapes.
    let field = |name: &str| {
        query
            .split(['&', '?'])
            .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
            .map(|v| v.replace("%2F", "/").replace("%3D", "="))
    };
    let pending = PENDING
        .lock()
        .expect("not poisoned")
        .as_mut()
        .and_then(|all| all.remove(&field("state")?));
    let done = match (pending, field("code")) {
        (Some(p), Some(code)) if p.id == id && p.since.elapsed() < EXPIRES => exchange(&p, &code),
        _ => Err("this sign-in is not one that was started here, or it was refused".into()),
    };
    Some(match done {
        Ok(()) => "Signed in. You can close this page and go back to TL Studio.".into(),
        Err(why) => format!("Not signed in: {why}"),
    })
}

/// `login`, `logout` or `check` one account; always answers with all of them.
pub fn act(body: &Value, port: u16) -> Result<Value, String> {
    let id = body["id"].as_str().unwrap_or_default();
    let known = [
        "chatgpt",
        "claude-account",
        "openrouter",
        "huggingface",
        "gemini-account",
    ];
    let mut url = None;
    if !id.is_empty() {
        if !known.contains(&id) {
            return Err("unknown account".into());
        }
        let program = ["chatgpt", "claude-account"].contains(&id);
        match body["do"].as_str() {
            Some("login") if program => sign_in_program(id)?,
            Some("login") => url = Some(authorize(id, port, body)?),
            Some("check") if program => {
                check_program(id)?;
            }
            Some("logout") => {
                if !program {
                    store::forget_key(id)?;
                    store::forget_key(&format!("{id}-refresh"))?;
                }
                // A program's own sign-in is left as it is; it is only not used.
                note(id, json!({}))?;
            }
            _ => {}
        }
    }
    let all: Vec<Value> = known
        .iter()
        .map(|id| json!({"id": id, "connected": connected(id)}))
        .collect();
    Ok(json!({"accounts": all, "url": url}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_sign_in_started_here_is_accepted() {
        let url = authorize("openrouter", 1234, &Value::Null).unwrap();
        assert!(url.starts_with(
            "https://openrouter.ai/auth?callback_url=http%3A%2F%2F127.0.0.1%3A1234%2Flocal"
        ));
        let made_up = callback("/local/provider-accounts/openrouter/oauth/callback?state=x&code=y");
        assert!(made_up.unwrap().starts_with("Not signed in"));
        assert!(callback("/app.js?state=x").is_none());
    }
}
