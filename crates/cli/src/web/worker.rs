//! One task from the page, run to its end on its own thread.

use super::Shared;
use super::images;
use super::models::{self, Pick};
use crate::agent::{Chat, Options, Setup, open_chat, setup};
use crate::store;
use serde_json::{Value, json};
use similar::TextDiff;
use std::path::Path;
use std::sync::Arc;
use tl_agent::checkpoint::{Change, Checkpoints};
use tl_agent::providers::{self, Protocol};
use tl_agent::tools::{TRIAL, Toolbox};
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
         ask with ask_user, one question at a time and at most three; otherwise build and say \
         what you assumed. What you build must be usable on a phone, have a label \
         on every field, keep the person's data (localStorage unless there is a server), show \
         it with textContent, and never hold a key or password. Make it look finished: one \
         font, a small palette with readable contrast, even spacing, styled buttons and fields, \
         and a friendly message where a list is still empty. After building or changing what the \
         app does, prove it with try_app: add or change something as a person would, expect to \
         see it, reload, and expect it again if it should be kept. Fix what fails, and do not \
         claim that something works which was not tried."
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
        Event::Result(result) => {
            if let Some(trial) = result.content.strip_prefix(TRIAL) {
                let (verdict, steps) = trial.split_once('\n').unwrap_or((trial, ""));
                shared.push(json!({"t": "trial", "passed": verdict == "passed",
                    "steps": steps.trim_end()}));
            }
        }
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

/// The same conversation with the next model that can be used.
fn move_on(
    chat: &Chat,
    options: &Options,
    used: &[Pick],
    first: &str,
    language: &str,
) -> Option<(Setup, Chat)> {
    let mut history = chat.history().ok()?;
    models::portable(&mut history);
    models::backups(used).into_iter().find_map(|pick| {
        let provider = providers::find(&pick.provider).ok()?;
        let setup = Setup {
            key: store::key(&provider),
            provider,
            model: pick.model,
        };
        let mut next = open_chat(options, &setup, first, true, true, &extra(language)).ok()?;
        next.restore(history.clone()).ok()?;
        Some((setup, next))
    })
}

pub(super) fn run(shared: &Arc<Shared>, root: &Path, text: &str) -> Result<(), String> {
    let (mut options, language) = shared.options();
    let stop = shared.stop_signal();
    let chat_id = store::current_chat(root)?;
    let saved = store::chat_session(root, &chat_id).ok();
    let wanted = options
        .provider
        .clone()
        .or_else(|| store::defaults().provider);
    // A history moves between providers that speak the same protocol; otherwise
    // a new conversation starts.
    let compatible = |id: &str| providers::find(id).is_ok_and(|p| p.protocol == Protocol::Openai);
    let saved = saved.and_then(|mut s| {
        let Some(wanted) = wanted.clone().filter(|w| *w != s.provider) else {
            return Some(s);
        };
        if !compatible(&wanted) || !compatible(&s.provider) {
            return None;
        }
        models::portable(&mut s.history);
        s.model = options.model.clone().or_else(|| {
            let defaults = store::defaults();
            defaults.model
        })?;
        s.provider = wanted;
        Some(s)
    });
    // The model chosen now wins over the one the conversation began with.
    if options.provider.is_none() {
        options.model = options.model.or_else(|| store::defaults().model);
    }
    let mut setup = setup(&options, saved.as_ref())?;
    let mut chat = open_chat(&options, &setup, text, true, true, &extra(&language))?;
    let mut session = match saved {
        Some(session) => {
            chat.restore(session.history.clone())?;
            chat.add_user(text);
            session
        }
        None => store::session_for(root, &chat_id, &setup.provider.id, &setup.model)?,
    };

    // Pictures the message names are shown to the model with it.
    let pictures = images::named_in(root, text);
    if !pictures.is_empty() {
        let mut history = chat.history()?;
        images::add(&mut history, setup.provider.protocol, &pictures);
        chat.restore(history)?;
    }

    let asker = shared.clone();
    let mut tools = Toolbox::open(root, Box::new(move |command| asker.ask(command)))?;
    let asker = shared.clone();
    tools.set_question(Box::new(move |question, options| {
        asker.question(question, options)
    }));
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
            outcome = async {
                let mut used = vec![Pick {
                    provider: setup.provider.id.clone(),
                    model: setup.model.clone(),
                }];
                let mut seeing = !pictures.is_empty();
                loop {
                    let outcome = run_checked(&mut chat, &mut tools, Limits::default(),
                                              &mut changed, |event| show(shared, event)).await;
                    // A model that takes no pictures gets the words alone.
                    if seeing && outcome.as_ref().err().is_some_and(|e| images::refused(e)) {
                        seeing = false;
                        let Ok(mut history) = chat.history() else {
                            break outcome;
                        };
                        images::remove(&mut history);
                        if chat.restore(history).is_ok() {
                            shared.push(json!({"t": "no_vision"}));
                            continue;
                        }
                        break outcome;
                    }
                    let limited = outcome.as_ref().err().is_some_and(|e| models::is_limit(e));
                    if !limited
                        || setup.provider.protocol != Protocol::Openai
                        || store::web_settings()["fallback"] == "off"
                        || used.len() > models::MAX_SWITCHES
                    {
                        break outcome;
                    }
                    let Some((next, moved)) = move_on(&chat, &options, &used, text, &language) else {
                        shared.push(json!({"t": "no_backup"}));
                        break outcome;
                    };
                    setup = next;
                    chat = moved;
                    used.push(Pick {
                        provider: setup.provider.id.clone(),
                        model: setup.model.clone(),
                    });
                    shared.push(json!({"t": "switched", "provider": setup.provider.name,
                        "model": setup.model}));
                }
            } => Some(outcome),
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
    session.provider = setup.provider.id.clone();
    session.model = setup.model.clone();
    // Pictures are not kept: they are large, and sent once.
    session.history = chat.history()?;
    images::remove(&mut session.history);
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
