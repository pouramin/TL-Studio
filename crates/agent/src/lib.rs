//! The agent loop. It asks a model what to do, runs the tools it calls and
//! sends the results back, until the model answers or a limit is reached.

pub mod anthropic_api;
pub mod openai_api;
pub mod providers;
pub mod tools;

use serde_json::Value;

/// A tool as every provider describes it: a name, when to use it, and a JSON schema.
#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: Value,
}

#[derive(Debug, Clone)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    /// The arguments, or why they could not be read.
    pub input: Result<Value, String>,
}

#[derive(Debug, Clone)]
pub struct ToolOutput {
    pub id: String,
    pub content: String,
    pub is_error: bool,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub input: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub output: u64,
}

impl Usage {
    pub fn total(&self) -> u64 {
        self.input + self.cache_read + self.cache_write + self.output
    }

    fn add(&mut self, other: Usage) {
        self.input += other.input;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
        self.output += other.output;
    }
}

#[derive(Debug, Clone)]
pub enum Next {
    /// Run these and report back.
    Tools(Vec<ToolCall>),
    /// The model is done.
    Done,
    /// The reply is incomplete or was refused; nothing in it may be run.
    Stopped(String),
}

#[derive(Debug, Clone)]
pub struct Reply {
    pub text: String,
    pub next: Next,
    pub usage: Usage,
}

/// One conversation with one provider. It keeps the history in the provider's
/// own format and only ever appends to it.
pub trait Conversation {
    /// Sends the history and records the reply. Text is passed to `on_text`
    /// as it arrives.
    fn send(
        &mut self,
        on_text: &mut dyn FnMut(&str),
    ) -> impl Future<Output = Result<Reply, String>>;
    /// The person says something more.
    fn add_user(&mut self, text: &str);
    /// Everything said so far, in the provider's format, to save and restore.
    fn history(&self) -> Result<Value, String>;
    /// Records one result for every call of the last reply.
    fn push_results(&mut self, results: Vec<ToolOutput>);
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub turns: u32,
    /// Stop once this many tokens were used, counting cached ones.
    pub tokens: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            turns: 40,
            tokens: 2_000_000,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Event<'a> {
    /// The next piece of the model's answer.
    Text(&'a str),
    Call(&'a ToolCall),
    Result(&'a ToolOutput),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    Done,
    Stopped(String),
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub end: End,
    pub turns: u32,
    pub usage: Usage,
}

/// Runs the conversation to its end.
pub async fn run(
    conversation: &mut impl Conversation,
    tools: &mut tools::Toolbox,
    limits: Limits,
    mut on_event: impl FnMut(Event),
) -> Result<Outcome, String> {
    let mut usage = Usage::default();
    let mut turns = 0;
    let end = loop {
        if turns >= limits.turns {
            break End::Stopped(format!("turn limit of {} reached", limits.turns));
        }
        if usage.total() >= limits.tokens {
            break End::Stopped(format!("token limit of {} reached", limits.tokens));
        }
        let reply = conversation
            .send(&mut |text| on_event(Event::Text(text)))
            .await?;
        turns += 1;
        usage.add(reply.usage);
        match reply.next {
            Next::Done => break End::Done,
            Next::Stopped(why) => break End::Stopped(why),
            Next::Tools(calls) => {
                // One at a time: a later call may depend on an earlier edit.
                let mut results = Vec::with_capacity(calls.len());
                for call in &calls {
                    on_event(Event::Call(call));
                    let result = tools.run(call).await;
                    on_event(Event::Result(&result));
                    results.push(result);
                }
                conversation.push_results(results);
            }
        }
    };
    Ok(Outcome { end, turns, usage })
}
