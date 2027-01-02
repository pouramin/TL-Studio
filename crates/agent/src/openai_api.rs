//! Any server that speaks OpenAI's chat completions: OpenAI, OpenRouter,
//! DeepSeek, Ollama and many others.

pub mod cli;
mod wire;

use crate::providers::Protocol;
use crate::{Conversation, Next, Reply, ToolCall, ToolOutput, ToolSpec, Usage};
use serde_json::{Map, Value, json};
use std::time::Duration;

const ATTEMPTS: u32 = 3;
/// Above this many prompt tokens, old tool results are dropped from the history.
const COMPACT_ABOVE: u64 = 100_000;
/// The newest messages are never touched.
const KEEP_MESSAGES: usize = 8;
const REMOVED: &str = "[Old result removed to save space. Run the tool again if you need it.]";

pub struct OpenAiCompatible {
    wire: Protocol,
    /// Where Codex keeps its sign-in.
    codex_home: Option<std::path::PathBuf>,
    /// The Google Cloud project, when signed in with an account.
    project: Option<String>,
    client: reqwest::Client,
    url: String,
    key: Option<String>,
    body: Value,
    compact_above: u64,
}

impl OpenAiCompatible {
    pub fn new(
        model: &str,
        system: &str,
        tools: &[ToolSpec],
        task: &str,
        base_url: &str,
        key: Option<String>,
    ) -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(30))
            // Longest silence in a streamed reply.
            .read_timeout(Duration::from_secs(600))
            // A redirect must not carry the key somewhere else.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| e.to_string())?;
        let tools: Vec<Value> = tools
            .iter()
            .map(|t| {
                json!({"type": "function", "function": {
                    "name": t.name, "description": t.description, "parameters": t.schema}})
            })
            .collect();
        let mut body = json!({"model": model, "tools": tools, "stream": true,
        "stream_options": {"include_usage": true},
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": task},
        ]});
        // OpenRouter caches Claude only when asked to.
        if base_url.contains("openrouter.ai") && model.starts_with("anthropic/") {
            body["cache_control"] = json!({"type": "ephemeral"});
        }
        Ok(Self {
            wire: Protocol::Openai,
            codex_home: None,
            project: None,
            client,
            url: format!("{}/chat/completions", base_url.trim_end_matches('/')),
            key,
            body,
            compact_above: COMPACT_ABOVE,
        })
    }

    /// Speaks the Responses or Gemini protocol instead of chat completions.
    pub fn speaking(mut self, wire: Protocol) -> Self {
        let base = self.url.trim_end_matches("/chat/completions").to_string();
        let model = self.body["model"].as_str().unwrap_or_default();
        self.url = match wire {
            Protocol::Responses => format!("{base}/responses"),
            Protocol::Codex | Protocol::ClaudeCode => {
                self.wire = wire;
                return self;
            }
            Protocol::Gemini => {
                let model = model.strip_prefix("models/").unwrap_or(model);
                // The name is part of the address.
                let model: String = model
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || "-._".contains(*c))
                    .collect();
                format!("{base}/models/{model}:streamGenerateContent?alt=sse")
            }
            _ => return self,
        };
        self.wire = wire;
        self
    }

    pub fn codex_home(mut self, home: std::path::PathBuf) -> Self {
        self.codex_home = Some(home);
        self
    }

    /// Signed in with a Google account: the key is a token, and use is
    /// counted against this project.
    pub fn google_project(mut self, project: String) -> Self {
        self.project = Some(project);
        self
    }

    /// Continues a saved conversation. The current system prompt is kept.
    pub fn restore(&mut self, history: Value) -> Result<(), String> {
        let Value::Array(saved) = history else {
            return Err("saved session: not a list of messages".into());
        };
        if let Some(messages) = self.body["messages"].as_array_mut() {
            messages.truncate(1);
            messages.extend(saved);
        }
        Ok(())
    }

    async fn post(&self) -> Result<reqwest::Response, String> {
        let mut attempt = 1;
        loop {
            let mut request = self.client.post(&self.url);
            request = match self.wire {
                Protocol::Responses => request.json(&wire::responses_request(&self.body)),
                Protocol::Gemini => request.json(&wire::gemini_request(&self.body)),
                _ => request.json(&self.body),
            };
            if let Some(key) = &self.key {
                request = match (self.wire, &self.project) {
                    (Protocol::Gemini, None) => request.header("x-goog-api-key", key),
                    (_, Some(project)) => request
                        .bearer_auth(key)
                        .header("x-goog-user-project", project),
                    _ => request.bearer_auth(key),
                };
            }
            let response = request.send().await.map_err(|e| e.to_string())?;
            let status = response.status();
            if status.is_success() {
                return Ok(response);
            }
            let busy = status.as_u16() == 429 || status.is_server_error();
            let body = response.text().await.unwrap_or_default();
            // A daily limit will not pass in a few seconds.
            if !busy || attempt == ATTEMPTS || body.contains("per-day") {
                return Err(format!("{} answered {status}: {}", self.url, reason(&body)));
            }
            tokio::time::sleep(Duration::from_secs(1 << attempt)).await;
            attempt += 1;
        }
    }

    fn push(&mut self, message: Value) {
        if let Some(messages) = self.body["messages"].as_array_mut() {
            messages.push(message);
        }
    }

    /// Replaces the content of old tool results, which are the bulk of a long history.
    fn compact(&mut self) {
        let Some(messages) = self.body["messages"].as_array_mut() else {
            return;
        };
        let old = messages.len().saturating_sub(KEEP_MESSAGES);
        for message in messages.iter_mut().take(old) {
            if message["role"] == "tool" {
                message["content"] = REMOVED.into();
            }
        }
    }
}

/// The server's own explanation, without the rest of its error object.
fn reason(body: &str) -> String {
    let parsed: Value = serde_json::from_str(body).unwrap_or_default();
    let message = parsed["error"]["message"].as_str().unwrap_or(body);
    message.chars().take(500).collect()
}

/// The pieces of one streamed reply.
#[derive(Default)]
struct Partial {
    text: String,
    calls: Vec<(String, String, String)>,
    /// Fields some servers need to see again, such as a model's reasoning.
    extra: Map<String, Value>,
    finish: String,
    model: Option<String>,
    cost: Option<f64>,
    prompt: u64,
    cached: u64,
    output: u64,
}

impl Partial {
    fn add(&mut self, event: &Value, on_text: &mut dyn FnMut(&str)) -> Result<(), String> {
        if !event["error"].is_null() {
            return Err(format!("the server reported: {}", event["error"]));
        }
        if let Some(model) = event["model"].as_str().filter(|m| !m.is_empty()) {
            self.model = Some(model.chars().take(200).collect());
        }
        let usage = &event["usage"];
        if usage.is_object() {
            self.cost = usage["cost"].as_f64();
            let count = |v: &Value| v.as_u64().unwrap_or(0);
            self.prompt = count(&usage["prompt_tokens"]);
            self.cached = count(&usage["prompt_tokens_details"]["cached_tokens"]);
            self.output = count(&usage["completion_tokens"]);
        }
        let choice = &event["choices"][0];
        if let Some(finish) = choice["finish_reason"].as_str() {
            self.finish = finish.to_string();
        }
        let delta = &choice["delta"];
        if let Some(text) = delta["content"].as_str()
            && !text.is_empty()
        {
            self.text.push_str(text);
            on_text(text);
        }
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            let index = call["index"].as_u64().unwrap_or(0) as usize;
            // Bounds what a broken server can make us allocate.
            if index >= 256 {
                return Err("too many tool calls in one reply".into());
            }
            if index >= self.calls.len() {
                self.calls.resize(index + 1, Default::default());
            }
            let slot = &mut self.calls[index];
            if let Some(id) = call["id"].as_str() {
                slot.0 = id.to_string();
            }
            if let Some(name) = call["function"]["name"].as_str() {
                slot.1.push_str(name);
            }
            if let Some(arguments) = call["function"]["arguments"].as_str() {
                slot.2.push_str(arguments);
            }
        }
        for (key, value) in delta.as_object().into_iter().flatten() {
            if matches!(key.as_str(), "reasoning_details" | "reasoning_content") {
                merge(self.extra.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        Ok(())
    }

    /// The reply as it goes back into the history.
    fn message(&self) -> Value {
        let mut message = self.extra.clone();
        message.insert("role".into(), "assistant".into());
        message.insert("content".into(), self.text.clone().into());
        if !self.calls.is_empty() {
            let calls: Vec<Value> = self
                .calls
                .iter()
                .map(|(id, name, arguments)| {
                    // A history with broken arguments would be rejected from then on.
                    let valid = serde_json::from_str::<Value>(arguments).is_ok();
                    let arguments = if valid { arguments.as_str() } else { "{}" };
                    json!({"id": id, "type": "function",
                           "function": {"name": name, "arguments": arguments}})
                })
                .collect();
            message.insert("tool_calls".into(), calls.into());
        }
        Value::Object(message)
    }
}

/// Joins streamed pieces: strings grow, list entries with the same `index` join.
fn merge(into: &mut Value, piece: &Value) {
    match (into, piece) {
        (Value::String(a), Value::String(b)) => a.push_str(b),
        (Value::Array(a), Value::Array(b)) => {
            for item in b {
                let same = item["index"]
                    .as_u64()
                    .and_then(|i| a.iter_mut().find(|x| x["index"].as_u64() == Some(i)));
                match same {
                    Some(Value::Object(old)) => {
                        for (key, value) in item.as_object().into_iter().flatten() {
                            if matches!(key.as_str(), "text" | "summary" | "data") {
                                merge(old.entry(key.clone()).or_insert(Value::Null), value);
                            } else if !value.is_null() {
                                old.insert(key.clone(), value.clone());
                            }
                        }
                    }
                    _ => a.push(item.clone()),
                }
            }
        }
        (into, piece) => {
            if !piece.is_null() {
                *into = piece.clone();
            }
        }
    }
}

impl OpenAiCompatible {
    async fn stream(&mut self, on_text: &mut dyn FnMut(&str)) -> Result<Partial, String> {
        let mut response = self.post().await?;
        let mut partial = Partial::default();
        // Server-sent events: `data: {json}` lines, ending with `data: [DONE]`.
        let mut pending: Vec<u8> = Vec::new();
        let mut done = false;
        while !done {
            let chunk = response.chunk().await.map_err(|e| e.to_string())?;
            done = chunk.is_none();
            pending.extend_from_slice(chunk.as_deref().unwrap_or(b"\n"));
            while let Some(end) = pending.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = pending.drain(..=end).collect();
                let line = String::from_utf8_lossy(&line);
                let Some(data) = line.trim_end().strip_prefix("data:") else {
                    continue;
                };
                if data.trim() == "[DONE]" {
                    continue;
                }
                let event = serde_json::from_str(data).map_err(|e| format!("bad event: {e}"))?;
                match self.wire {
                    Protocol::Responses => wire::responses_event(&mut partial, &event, on_text)?,
                    Protocol::Gemini => wire::gemini_event(&mut partial, &event, on_text)?,
                    _ => partial.add(&event, on_text)?,
                }
            }
        }
        Ok(partial)
    }
}

impl Conversation for OpenAiCompatible {
    async fn send(&mut self, on_text: &mut dyn FnMut(&str)) -> Result<Reply, String> {
        let partial = match self.wire {
            Protocol::Codex => {
                cli::turn(&self.body, "codex", self.codex_home.as_deref(), on_text).await?
            }
            Protocol::ClaudeCode => cli::turn(&self.body, "claude", None, on_text).await?,
            _ => self.stream(on_text).await?,
        };
        let usage = Usage {
            input: partial.prompt.saturating_sub(partial.cached),
            cache_read: partial.cached,
            cache_write: 0,
            output: partial.output,
        };
        let calls: Vec<ToolCall> = partial
            .calls
            .iter()
            .map(|(id, name, arguments)| ToolCall {
                id: id.clone(),
                name: name.clone(),
                input: serde_json::from_str(arguments)
                    .map_err(|e| format!("Arguments are not valid JSON: {e}")),
            })
            .collect();
        let next = match partial.finish.as_str() {
            // Some servers report "stop" for a reply that holds tool calls.
            "tool_calls" | "stop" if !calls.is_empty() => Next::Tools(calls),
            "stop" => Next::Done,
            "" => Next::Stopped("the reply ended early".into()),
            other => Next::Stopped(format!("the model stopped: {other}")),
        };
        if !matches!(next, Next::Stopped(_)) {
            // Compaction first, so the new reply and its results stay whole.
            if partial.prompt > self.compact_above {
                self.compact();
            }
            self.push(partial.message());
        }
        Ok(Reply {
            text: partial.text,
            next,
            usage,
            model: partial.model,
            cost: partial.cost,
        })
    }

    fn add_user(&mut self, text: &str) {
        self.push(json!({"role": "user", "content": text}));
    }

    fn history(&self) -> Result<Value, String> {
        let messages = self.body["messages"].as_array();
        // The system prompt is not part of the conversation.
        Ok(messages.map_or(Value::Null, |m| m[1..].to_vec().into()))
    }

    fn push_results(&mut self, results: Vec<ToolOutput>) {
        for result in results {
            self.push(
                json!({"role": "tool", "tool_call_id": result.id, "content": result.content}),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compaction_drops_only_old_tool_results() {
        let mut chat = OpenAiCompatible::new("m", "s", &[], "t", "http://localhost", None).unwrap();
        for i in 0..10 {
            chat.push(json!({"role": "tool", "tool_call_id": i.to_string(), "content": "big"}));
        }
        chat.compact();
        let history = chat.history().unwrap();
        assert_eq!(history[0]["content"], "t");
        assert_eq!(history[1]["content"], REMOVED);
        assert_eq!(history[10]["content"], "big");
    }

    #[test]
    fn streamed_reasoning_is_joined_by_index() {
        let mut all = Value::Null;
        for piece in ["a", "b"] {
            merge(
                &mut all,
                &json!([{"index": 0, "type": "reasoning.text", "text": piece}]),
            );
        }
        assert_eq!(
            all,
            json!([{"index": 0, "type": "reasoning.text", "text": "ab"}])
        );
    }
}
