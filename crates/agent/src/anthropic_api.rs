//! Claude, through the official SDK. The key is the person's own API key (or an
//! `ant auth login` profile); claude.ai subscription logins are not used.

use crate::{Conversation, Next, Reply, ToolCall, ToolOutput, ToolSpec, Usage};
use anthropic::types::beta::messages::{
    BetaCacheControlEphemeral, BetaCompact20260112Edit, BetaContentBlock,
    BetaContextManagementConfig, BetaEffortLevel, BetaFallbacksParam, BetaMessageParam,
    BetaOutputConfig, BetaStopReason, BetaTool, BetaToolInputSchema, BetaToolResultBlockParam,
    MessageCreateParams,
};
use anthropic::{Client, ClientBuilder};
use serde_json::Value;

pub const DEFAULT_MODEL: &str = "claude-opus-5-6";
const MAX_TOKENS: i64 = 64_000;

pub struct Claude {
    client: Client,
    params: MessageCreateParams,
}

impl Claude {
    /// Continues a saved conversation with something more from the person.
    pub fn restore(&mut self, history: Value) -> Result<(), String> {
        let messages: Vec<BetaMessageParam> =
            serde_json::from_value(history).map_err(|e| format!("saved session: {e}"))?;
        self.params.messages = messages;
        Ok(())
    }

    /// `base_url` is for a gateway or a test server; `None` is Anthropic.
    /// `api_key` replaces what the environment provides.
    pub fn new(
        model: &str,
        effort: &str,
        system: &str,
        tools: &[ToolSpec],
        task: &str,
        base_url: Option<&str>,
        api_key: Option<&str>,
    ) -> Result<Self, String> {
        let mut builder = ClientBuilder::from_env();
        if let Some(url) = base_url {
            builder = builder.base_url(url);
        }
        if let Some(key) = api_key {
            builder = builder.api_key(key);
        }
        let client = builder.build().map_err(|e| e.to_string())?;
        let mut params =
            MessageCreateParams::new(model, [BetaMessageParam::user(task)], MAX_TOKENS)
                .system(system)
                // Each turn repeats the one before, so it is read from the cache.
                .cache_control(BetaCacheControlEphemeral::new())
                .output_config(
                    BetaOutputConfig::new()
                        .effort(BetaEffortLevel::try_from(effort).map_err(|e| e.to_string())?),
                )
                // A refused request is retried on a model Anthropic picks.
                .add_beta("server-side-fallback-2026-07-01")
                // Long conversations are summarised by the server.
                .add_beta("compact-2026-01-12")
                .context_management(
                    BetaContextManagementConfig::new().add_edit(BetaCompact20260112Edit::new()),
                )
                .fallbacks(BetaFallbacksParam::Default);
        for tool in tools {
            let schema =
                BetaToolInputSchema::try_from(tool.schema.clone()).map_err(|e| e.to_string())?;
            params =
                params.add_tool(BetaTool::new(tool.name, schema).description(tool.description));
        }
        Ok(Self { client, params })
    }
}

impl Conversation for Claude {
    async fn send(&mut self, on_text: &mut dyn FnMut(&str)) -> Result<Reply, String> {
        let mut stream = self
            .client
            .beta()
            .messages()
            .create_stream(&self.params)
            .accumulate()
            .await
            .map_err(|e| e.to_string())?;
        while let Some(event) = stream.try_next().await.map_err(|e| e.to_string())? {
            if let Some(text) = event.text_delta() {
                on_text(text);
            }
        }
        let mut message = stream.final_message().await.map_err(|e| e.to_string())?;

        // What a refused model produced before the fallback must not be run or sent back.
        if let Some(at) = message.content.iter().rposition(|b| b.kind() == "fallback") {
            let mut i = 0;
            message.content.retain(|block| {
                let keep = i >= at
                    || !matches!(
                        block,
                        BetaContentBlock::Thinking(_)
                            | BetaContentBlock::RedactedThinking(_)
                            | BetaContentBlock::ToolUse(_)
                    );
                i += 1;
                keep
            });
        }
        // The API rejects empty text in a request.
        message
            .content
            .retain(|b| !matches!(b, BetaContentBlock::Text(t) if t.text.is_empty()));

        let usage = Usage {
            input: message.usage.input_tokens.max(0) as u64,
            cache_read: message.usage.cache_read_input_tokens.unwrap_or(0).max(0) as u64,
            cache_write: message
                .usage
                .cache_creation_input_tokens
                .unwrap_or(0)
                .max(0) as u64,
            output: message.usage.output_tokens.max(0) as u64,
        };
        let text = message.text();
        let model = serde_json::to_value(&message.model)
            .ok()
            .and_then(|m| m.as_str().map(str::to_string));
        let next = match &message.stop_reason {
            Some(BetaStopReason::ToolUse) => Next::Tools(
                message
                    .content
                    .iter()
                    .filter_map(|b| match b {
                        BetaContentBlock::ToolUse(call) => Some(ToolCall {
                            id: call.id.clone(),
                            name: call.name.clone(),
                            input: Ok(call.input.clone()),
                        }),
                        _ => None,
                    })
                    .collect(),
            ),
            Some(BetaStopReason::EndTurn) => Next::Done,
            other => Next::Stopped(format!("the model stopped: {other:?}")),
        };
        // A reply that may not be run is not kept either.
        if !matches!(next, Next::Stopped(_)) {
            self.params = std::mem::replace(&mut self.params, empty()).add_message(message);
        }
        Ok(Reply {
            text,
            next,
            usage,
            model,
            cost: None,
        })
    }

    fn add_user(&mut self, text: &str) {
        self.params =
            std::mem::replace(&mut self.params, empty()).add_message(BetaMessageParam::user(text));
    }

    fn history(&self) -> Result<Value, String> {
        serde_json::to_value(&self.params.messages).map_err(|e| e.to_string())
    }

    fn push_results(&mut self, results: Vec<ToolOutput>) {
        let blocks: Vec<_> = results
            .into_iter()
            .map(|r| {
                BetaToolResultBlockParam::new(r.id)
                    .content(r.content)
                    .is_error(r.is_error)
            })
            .collect();
        // All results of one reply go in one message.
        self.params = std::mem::replace(&mut self.params, empty())
            .add_message(BetaMessageParam::user(blocks));
    }
}

/// A placeholder while the real parameters are moved through a builder method.
fn empty() -> MessageCreateParams {
    MessageCreateParams::new("", Vec::<BetaMessageParam>::new(), 1)
}
