//! Any server that speaks OpenAI's chat completions: OpenAI, OpenRouter,
//! DeepSeek, Ollama and many others.

use crate::{Conversation, Next, Reply, ToolCall, ToolOutput, ToolSpec, Usage};
use serde_json::{Value, json};
use std::time::Duration;

pub const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";
const ATTEMPTS: u32 = 3;

pub struct OpenAiCompatible {
    client: reqwest::Client,
    url: String,
    key: Option<String>,
    body: Value,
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
            .timeout(Duration::from_secs(600))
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
        Ok(Self {
            client,
            url: format!("{}/chat/completions", base_url.trim_end_matches('/')),
            key,
            body: json!({"model": model, "tools": tools, "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": task},
            ]}),
        })
    }

    async fn post(&self) -> Result<Value, String> {
        let mut attempt = 1;
        loop {
            let mut request = self.client.post(&self.url).json(&self.body);
            if let Some(key) = &self.key {
                request = request.bearer_auth(key);
            }
            let response = request.send().await.map_err(|e| e.to_string())?;
            let status = response.status();
            if status.is_success() {
                return response.json().await.map_err(|e| e.to_string());
            }
            let busy = status.as_u16() == 429 || status.is_server_error();
            if !busy || attempt == ATTEMPTS {
                let detail: String = response
                    .text()
                    .await
                    .unwrap_or_default()
                    .chars()
                    .take(500)
                    .collect();
                return Err(format!("{} answered {status}: {detail}", self.url));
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
}

impl Conversation for OpenAiCompatible {
    async fn send(&mut self) -> Result<Reply, String> {
        let mut response = self.post().await?;
        let count = |v: &Value| v.as_u64().unwrap_or(0);
        let prompt = count(&response["usage"]["prompt_tokens"]);
        let cached = count(&response["usage"]["prompt_tokens_details"]["cached_tokens"]);
        let usage = Usage {
            input: prompt.saturating_sub(cached),
            cache_read: cached,
            cache_write: 0,
            output: count(&response["usage"]["completion_tokens"]),
        };
        let choice = &mut response["choices"][0];
        let finish = choice["finish_reason"].as_str().unwrap_or("").to_string();
        let message = choice["message"].take();
        if !message.is_object() {
            return Err(format!("{} sent no message", self.url));
        }
        let text = message["content"].as_str().unwrap_or("").to_string();
        let calls: Vec<ToolCall> = message["tool_calls"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|call| {
                let arguments = call["function"]["arguments"].as_str().unwrap_or("");
                ToolCall {
                    id: call["id"].as_str().unwrap_or("").to_string(),
                    name: call["function"]["name"].as_str().unwrap_or("").to_string(),
                    input: serde_json::from_str(arguments)
                        .map_err(|e| format!("Arguments are not valid JSON: {e}")),
                }
            })
            .collect();
        let next = match finish.as_str() {
            // Some servers report "stop" for a reply that holds tool calls.
            "tool_calls" | "stop" if !calls.is_empty() => Next::Tools(calls),
            "stop" => Next::Done,
            other => Next::Stopped(format!("the model stopped: {other}")),
        };
        if !matches!(next, Next::Stopped(_)) {
            self.push(message);
        }
        Ok(Reply { text, next, usage })
    }

    fn push_results(&mut self, results: Vec<ToolOutput>) {
        for result in results {
            self.push(
                json!({"role": "tool", "tool_call_id": result.id, "content": result.content}),
            );
        }
    }
}
