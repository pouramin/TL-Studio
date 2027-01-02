//! The agent loop. It asks a model what to do, runs the tools it calls and
//! sends the results back, until the model answers or a limit is reached.

pub mod anthropic_api;
pub mod audit;
pub mod catalog;
pub mod checkpoint;
pub mod checks;
pub mod discover;
mod git;
pub mod jev;
pub mod lsp;
pub mod mcp;
pub mod oauth;
pub mod openai_api;
pub mod providers;
pub mod publish;
pub mod sandbox;
pub mod site;
pub mod templates;
pub mod tools;
pub mod trial;
pub mod updates;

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
    /// The model that answered, which a router may choose itself.
    pub model: Option<String>,
    /// In US dollars, where the provider says.
    pub cost: Option<f64>,
}

/// What one request to the model took.
#[derive(Debug, Clone)]
pub struct Turn {
    pub model: Option<String>,
    pub usage: Usage,
    pub cost: Option<f64>,
    pub millis: u64,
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
    /// A reply arrived.
    Turn(&'a Turn),
    /// The checks are about to run.
    Checking,
    Checked(&'a tools::Checked),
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

/// How often the model is sent back to fix what a check found.
const FIX_ROUNDS: u32 = 3;

/// Decides whether the project changed since the task began.
pub type Changed<'a> = &'a mut dyn FnMut() -> bool;

/// Runs the conversation, and does not call it done while a check fails.
/// `changed` says whether the task altered the project; without a change there
/// is nothing to check.
pub async fn run_checked(
    conversation: &mut impl Conversation,
    tools: &mut tools::Toolbox,
    limits: Limits,
    changed: Changed<'_>,
    mut on_event: impl FnMut(Event),
) -> Result<Outcome, String> {
    let mut left = limits;
    let mut total = Outcome {
        end: End::Done,
        turns: 0,
        usage: Usage::default(),
    };
    for round in 0.. {
        let outcome = run(conversation, tools, left, &mut on_event).await?;
        total.turns += outcome.turns;
        total.usage.add(outcome.usage);
        left.turns = left.turns.saturating_sub(outcome.turns);
        left.tokens = left.tokens.saturating_sub(outcome.usage.total());
        total.end = outcome.end;
        if total.end != End::Done || !changed() {
            break;
        }
        let weakened = tools.detect_checks();
        if !tools.has_checks() {
            break;
        }
        on_event(Event::Checking);
        let results = tools.check().await;
        results.iter().for_each(|r| on_event(Event::Checked(r)));
        let failed: Vec<&tools::Checked> = results.iter().filter(|r| !r.passed).collect();
        if failed.is_empty() {
            if !weakened.is_empty() {
                total.end = End::Stopped(format!(
                    "the checks pass, but this task changed what they run: {}",
                    weakened.join(", ")
                ));
            }
            break;
        }
        let names: Vec<&str> = failed.iter().map(|r| r.label.as_str()).collect();
        if failed.iter().any(|r| !r.ran) {
            total.end = End::Stopped(format!("changed but not verified: {}", names.join(", ")));
            break;
        }
        if round == FIX_ROUNDS || left.turns == 0 {
            total.end = End::Stopped(format!("still failing: {}", names.join(", ")));
            break;
        }
        let mut report = String::from(
            "The project does not pass its checks, so the task is not done. Fix the cause \
             without removing or weakening tests or checks. If a failure has nothing to do \
             with your change, say so plainly.\n",
        );
        for r in failed {
            report.push_str(&format!("\n$ {}\n{}\n", r.label, r.output));
        }
        conversation.add_user(&report);
    }
    Ok(total)
}

/// A step repeated this often with the same answer gets the model told so,
/// and twice as often ends the task.
const SAME_STEP: u32 = 3;

/// Runs the conversation to its end.
pub async fn run(
    conversation: &mut impl Conversation,
    tools: &mut tools::Toolbox,
    limits: Limits,
    mut on_event: impl FnMut(Event),
) -> Result<Outcome, String> {
    let mut usage = Usage::default();
    let mut turns = 0;
    // What each call last answered, and how many times in a row it did.
    let mut seen: std::collections::HashMap<(String, String), (String, u32)> = Default::default();
    let end = loop {
        if turns >= limits.turns {
            break End::Stopped(format!("turn limit of {} reached", limits.turns));
        }
        if usage.total() >= limits.tokens {
            break End::Stopped(format!("token limit of {} reached", limits.tokens));
        }
        let asked = std::time::Instant::now();
        let reply = conversation
            .send(&mut |text| on_event(Event::Text(text)))
            .await?;
        turns += 1;
        usage.add(reply.usage);
        on_event(Event::Turn(&Turn {
            model: reply.model,
            usage: reply.usage,
            cost: reply.cost,
            millis: asked.elapsed().as_millis() as u64,
        }));
        match reply.next {
            Next::Done => break End::Done,
            Next::Stopped(why) => break End::Stopped(why),
            Next::Tools(calls) => {
                // One at a time: a later call may depend on an earlier edit.
                let mut results = Vec::with_capacity(calls.len());
                let mut stuck = false;
                for call in &calls {
                    on_event(Event::Call(call));
                    let mut result = tools.run(call).await;
                    on_event(Event::Result(&result));
                    let input = format!("{:?}", call.input);
                    let last = seen.entry((call.name.clone(), input)).or_default();
                    if last.0 == result.content {
                        last.1 += 1;
                    } else {
                        *last = (result.content.clone(), 1);
                    }
                    if last.1 >= SAME_STEP {
                        stuck |= last.1 >= SAME_STEP * 2;
                        result.content.push_str(&format!(
                            "\n\nYou made this same call {} times and got the same answer. \
                             Do something else, or say what is in the way.",
                            last.1
                        ));
                    }
                    results.push(result);
                }
                // Every call has its result, so the history stays usable.
                conversation.push_results(results);
                if stuck {
                    break End::Stopped("the model kept repeating the same step".into());
                }
            }
        }
    };
    Ok(Outcome { end, turns, usage })
}
