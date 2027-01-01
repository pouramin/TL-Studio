//! One task from the page, run to its end on its own thread.

use super::Shared;
use crate::agent::{open_chat, setup};
use crate::store;
use serde_json::{Value, json};
use similar::TextDiff;
use std::path::Path;
use std::sync::Arc;
use tl_agent::checkpoint::{Change, Checkpoints};
use tl_agent::tools::Toolbox;
use tl_agent::{Conversation, End, Event, Limits, run_checked};

const MAX_DIFF_LINES: usize = 400;
const MAX_DIFF_BYTES: usize = 400_000;

/// What the model is told when the person works through the page.
fn extra(language: &str) -> String {
    let language = if language == "en" {
        "English"
    } else {
        "Persian"
    };
    format!(
        " The person uses a web page and may never have seen a terminal: answer in {language} \
         unless they write in another language, briefly and without jargon, and say how to try \
         what you made. The page beside the chat already shows \
         the app: never tell them to open or double-click a file. Look at files with your own \
         tools, not with shell commands, which they are asked to allow. In an empty project, unless asked otherwise, build a web app out of plain \
         index.html, CSS and JavaScript files, which the page can show directly; more_tools has \
         safe templates to start from. If something that changes what you build is left open, \
         ask up to three short questions, each with a suggested answer, and stop; otherwise \
         build and say what you assumed. What you build must be usable on a phone, have a label \
         on every field, keep the person's data (localStorage unless there is a server), show \
         it with textContent, and never hold a key or password. Make it look finished: one \
         font, a small palette with readable contrast, even spacing, styled buttons and fields, \
         and a friendly message where a list is still empty."
    )
}

/// Each changed file with its differences, for the page to show.
fn describe(changes: &[Change]) -> Vec<Value> {
    changes
        .iter()
        .map(|c| {
            let (before, after) = (
                c.before.as_deref().unwrap_or(""),
                c.after.as_deref().unwrap_or(""),
            );
            // Comparing huge files costs more than anyone would read.
            let diff = if before.len() + after.len() > MAX_DIFF_BYTES {
                "…".to_string()
            } else {
                TextDiff::from_lines(before, after)
                    .unified_diff()
                    .context_radius(3)
                    .to_string()
            };
            let mut lines: Vec<&str> = diff.lines().take(MAX_DIFF_LINES + 1).collect();
            if lines.len() > MAX_DIFF_LINES {
                lines[MAX_DIFF_LINES] = "…";
            }
            let kind = match (&c.before, &c.after) {
                (None, _) => "added",
                (_, None) => "removed",
                _ => "changed",
            };
            json!({"path": c.path, "kind": kind, "diff": lines.join("\n")})
        })
        .collect()
}

fn show(shared: &Shared, event: Event) {
    match event {
        Event::Text(text) => shared.push(json!({"t": "text", "text": text})),
        Event::Call(call) => {
            let input = call.input.clone().unwrap_or_default();
            // Only what a person can make sense of, not whole file contents.
            let detail = ["path", "command", "query", "name", "pattern"]
                .iter()
                .find_map(|key| input[key].as_str())
                .or_else(|| input["edits"][0]["path"].as_str())
                .unwrap_or_default();
            let detail: String = detail.chars().take(200).collect();
            shared.push(json!({"t": "tool", "name": call.name, "detail": detail}));
        }
        Event::Result(result) if result.is_error => {
            let text: String = result.content.chars().take(500).collect();
            shared.push(json!({"t": "tool_error", "text": text}));
        }
        Event::Result(_) => {}
        Event::Turn(turn) => {
            let usage = turn.usage;
            shared.push(
                json!({"t": "turn", "model": turn.model, "millis": turn.millis,
                "input": usage.input + usage.cache_read + usage.cache_write,
                "cached": usage.cache_read, "output": usage.output, "cost": turn.cost}),
            );
        }
        Event::Checking => shared.push(json!({"t": "checking"})),
        Event::Checked(check) => shared.push(json!({"t": "check", "label": check.label,
            "passed": check.passed, "output": check.output})),
    }
}

pub(super) fn run(shared: &Arc<Shared>, root: &Path, text: &str) -> Result<(), String> {
    let (mut options, language) = shared.options();
    let stop = shared.stop_signal();
    let saved = store::last_session(root).ok();
    let wanted = options
        .provider
        .clone()
        .or_else(|| store::defaults().provider);
    // A history cannot move to another provider: a new conversation starts.
    let saved = saved.filter(|s| wanted.as_ref().is_none_or(|w| *w == s.provider));
    // The model chosen now wins over the one the conversation began with.
    if options.provider.is_none() {
        options.model = options.model.or_else(|| store::defaults().model);
    }
    let setup = setup(&options, saved.as_ref())?;
    let mut chat = open_chat(&options, &setup, text, true, &extra(&language))?;
    let mut session = match saved {
        Some(session) => {
            chat.restore(session.history.clone())?;
            chat.add_user(text);
            session
        }
        None => store::new_session(root, &setup.provider.id, &setup.model)?,
    };
    session.model = setup.model.clone();

    let asker = shared.clone();
    let mut tools = Toolbox::open(root, Box::new(move |command| asker.ask(command)))?;
    tools.use_sandbox();
    tools.use_web_audit();
    tools.set_servers(store::tool_servers()?);
    tools.detect_checks();
    tools.remember_problems();
    let checkpoints = Checkpoints::new(root, &store::data_dir()?)?;
    let (checkpoint, before) = checkpoints.take()?;
    let mut changed = || checkpoints.state().map_or(true, |now| now != before);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let outcome = runtime.block_on(async {
        tokio::select! {
            // Stop is looked at first, every time.
            biased;
            () = stop.notified() => None,
            outcome = run_checked(&mut chat, &mut tools, Limits::default(), &mut changed,
                                  |event| show(shared, event)) => Some(outcome),
        }
    });

    // What changed is shown however the task ended.
    let changes = checkpoints.changes(&before)?;
    if changes.is_empty() {
        checkpoints.forget(&checkpoint);
    } else {
        let list = describe(&changes);
        shared.push(json!({"t": "changes", "files": list}));
    }
    let Some(outcome) = outcome else {
        // The history may end half way through a tool call, so it is not kept.
        shared.push(json!({"t": "end", "ok": false, "reason": "stopped"}));
        return Ok(());
    };
    session.history = chat.history()?;
    store::save_session(&session)?;
    let outcome = outcome?;
    let (ok, reason) = match outcome.end {
        End::Done => (true, String::new()),
        End::Stopped(why) => (false, why),
    };
    shared.push(json!({"t": "end", "ok": ok, "reason": reason,
        "tokens": outcome.usage.total()}));
    Ok(())
}
