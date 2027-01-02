//! The page a person works in instead of a terminal. It is served to this
//! machine only, and every request must carry the token the program was
//! started with.

pub(crate) mod accounts;
mod decide;
mod dev;
mod files;
mod git;
mod ide;
mod images;
mod intel;
mod models;
mod offers;
mod prefs;
mod preview;
mod router;
mod search;
mod terminal;
mod toolbox;
mod worker;

use crate::agent::Options;
use crate::store;
use preview::header;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tiny_http::{Method, Request, Response, Server};
use tl_agent::checkpoint::Checkpoints;
use tl_agent::{providers, sandbox};
use tokio::sync::Notify;

const PAGE: &str = include_str!("ui/index.html");
const SCRIPT: &str = include_str!("ui/app.js");
const STYLE: &str = include_str!("ui/app.css");
const FONT: &[u8] = include_bytes!("ui/vazirmatn.woff2");
/// The font's licence asks to travel with it, so the program carries both.
const FONT_LICENCE: &str = include_str!("ui/vazirmatn-OFL.txt");
/// The editor's libraries (CodeMirror and xterm.js, both MIT), kept packed.
const VENDOR: &[u8] = include_bytes!("ui/vendor/vendor.js.gz");
const VENDOR_STYLE: &str = include_str!("ui/vendor/vendor.css");
const VENDOR_LICENCES: &str = include_str!("ui/vendor/LICENSES.txt");
const IDE: &str = include_str!("ui/ide.js");
const TOOLS: &str = include_str!("ui/tools.js");
const OFFERS: &str = include_str!("ui/offers.js");
const CHATS: &str = include_str!("ui/chats.js");
const PREFS: &str = include_str!("ui/prefs.js");
const ROUTER: &str = include_str!("ui/router.js");
const ACCOUNTS: &str = include_str!("ui/accounts.js");
const MARKDOWN: &str = include_str!("ui/markdown.js");
/// Room for a whole file from the editor.
const MAX_BODY: u64 = 5_000_000;
const POLL: Duration = Duration::from_secs(20);
/// Events kept in the project, so the conversation is there next time.
const KEPT_EVENTS: usize = 2000;

#[derive(Default)]
struct State {
    /// Which list of events this is; it changes with the project.
    epoch: u64,
    events: Vec<Value>,
    /// Raised on every change the page should reload its information for.
    version: u64,
    busy: bool,
    /// A command waiting for the person, by number.
    ask: Option<(u64, String)>,
    answer: Option<bool>,
    /// A question of the agent's waiting for the person: number, words, suggestions.
    question: Option<(u64, String, Vec<String>)>,
    reply: Option<String>,
    asked: u64,
    dev: Option<dev::Dev>,
}

/// What the desktop window can do that a browser page cannot ask for.
pub struct Shell {
    pub pick_folder: Box<dyn Fn() -> Option<PathBuf> + Send + Sync>,
    pub devtools: Box<dyn Fn() + Send + Sync>,
}

pub(crate) struct Shared {
    shell: OnceLock<Shell>,
    terminals: terminal::Terminals,
    servers: Mutex<intel::Servers>,
    /// How much each model can hold, once asked.
    contexts: Mutex<HashMap<String, Option<u64>>>,
    state: Mutex<State>,
    changed: Condvar,
    /// One per task, so a press that came late cannot stop the next one.
    stop: Mutex<Arc<Notify>>,
    root: preview::Root,
    base: Options,
    token: String,
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .expect("no thread panics while holding it")
    }

    fn push(&self, event: Value) {
        self.lock().events.push(event);
        self.changed.notify_all();
    }

    fn touch(&self) {
        self.lock().version += 1;
        self.changed.notify_all();
    }

    fn stop_signal(&self) -> Arc<Notify> {
        self.stop.lock().expect("not poisoned").clone()
    }

    /// Ends the running task, answering "no" to anything it is asking.
    fn halt(&self) {
        let mut state = self.lock();
        if state.busy {
            if state.ask.is_some() {
                state.answer = Some(false);
            }
            if state.question.is_some() {
                state.reply = Some(String::new());
            }
            self.stop_signal().notify_one();
            self.changed.notify_all();
        }
    }

    /// Blocks the task until the person answers the agent's question. An empty
    /// answer is none.
    fn question(&self, question: &str, options: &[String]) -> Option<String> {
        let mut state = self.lock();
        state.asked += 1;
        state.question = Some((state.asked, question.to_string(), options.to_vec()));
        state.reply = None;
        self.changed.notify_all();
        while state.reply.is_none() {
            state = self.changed.wait(state).expect("not poisoned");
        }
        state.question = None;
        let reply = state.reply.take().filter(|r| !r.is_empty());
        state
            .events
            .push(json!({"t": "answered", "question": question, "answer": reply}));
        self.changed.notify_all();
        reply
    }

    /// The tier of this chat's last task, if it did not finish.
    fn failed_tier(&self) -> Option<router::Tier> {
        router::failed_before(&self.lock().events)
    }

    /// Blocks the task until the person answers.
    fn ask(&self, command: &str) -> bool {
        let project = self.project();
        let mut state = self.lock();
        if project.is_some_and(|p| store::allowed(&p).iter().any(|c| c == command)) {
            return true;
        }
        state.asked += 1;
        state.ask = Some((state.asked, command.to_string()));
        state.answer = None;
        self.changed.notify_all();
        while state.answer.is_none() {
            state = self.changed.wait(state).expect("not poisoned");
        }
        state.ask = None;
        let yes = state.answer.take() == Some(true);
        state
            .events
            .push(json!({"t": "asked", "command": command, "yes": yes}));
        self.changed.notify_all();
        yes
    }

    fn language(&self) -> String {
        let settings = store::web_settings();
        settings["lang"].as_str().unwrap_or("fa").to_string()
    }

    fn options(&self) -> (Options, String) {
        (self.base.clone(), self.language())
    }

    fn project(&self) -> Option<PathBuf> {
        self.root.lock().expect("not poisoned").clone()
    }

    /// Makes `path` the project the page works on.
    fn open(&self, path: &Path) -> Result<(), String> {
        let path = fs::canonicalize(path).map_err(|e| {
            if path.as_os_str().is_empty() {
                "choose a folder first".to_string()
            } else {
                format!("{}: {e}", path.display())
            }
        })?;
        if !path.is_dir() {
            return Err(format!("{}: not a folder", path.display()));
        }
        // Fails early for a folder that holds this program's own data.
        Checkpoints::new(&path, &store::data_dir()?)?;
        let mut settings = store::web_settings();
        let text = path.to_string_lossy().into_owned();
        let mut recent = recent_projects();
        recent.retain(|p| *p != text);
        recent.insert(0, text);
        recent.truncate(20);
        settings["recent"] = json!(recent);
        store::save_web_settings(&settings)?;
        let events = read_events(&path);
        let mut state = self.lock();
        if state.busy {
            return Err("a task is already running".into());
        }
        let old_dev = state.dev.take();
        state.epoch += 1;
        state.version += 1;
        state.events = events;
        *self.root.lock().expect("not poisoned") = Some(path);
        self.changed.notify_all();
        drop(state);
        drop(old_dev);
        // A terminal left in the old project would act on the wrong files.
        self.terminals.close_all();
        self.servers.lock().expect("not poisoned").clear();
        Ok(())
    }

    /// Moves to another chat of the project, a new one when `id` is empty, or
    /// takes `remove` away.
    fn chat(&self, id: &str, remove: &str) -> Result<(), String> {
        let mut state = self.lock();
        let root = self.project().ok_or("open a project first")?;
        if state.busy {
            return Err("a task is already running".into());
        }
        let current = store::current_chat(&root)?;
        if !remove.is_empty() {
            store::delete_chat(&root, remove)?;
            if remove != current {
                state.version += 1;
                self.changed.notify_all();
                return Ok(());
            }
            store::new_chat(&root)?;
        } else if id.is_empty() {
            store::new_chat(&root)?;
        } else if store::chats(&root).iter().any(|(known, _)| known == id) {
            store::set_current_chat(&root, id)?;
        } else {
            return Err("no such chat".into());
        }
        state.events = read_events(&root);
        state.epoch += 1;
        state.version += 1;
        self.changed.notify_all();
        Ok(())
    }

    /// Writes the conversation beside the project, joining the streamed pieces.
    fn save_events(&self, root: &Path) {
        let mut joined: Vec<Value> = Vec::new();
        for event in &self.lock().events {
            let piece = (event["t"] == "text")
                .then(|| event["text"].as_str())
                .flatten();
            match (piece, joined.last_mut()) {
                (Some(piece), Some(last)) if last["t"] == "text" => {
                    let whole = format!("{}{piece}", last["text"].as_str().unwrap_or_default());
                    last["text"] = whole.into();
                }
                _ => joined.push(event.clone()),
            }
        }
        let skip = joined.len().saturating_sub(KEPT_EVENTS);
        // Losing the transcript must not fail the task that made it.
        if let Ok(path) =
            store::current_chat(root).and_then(|id| store::chat_events_path(root, &id))
        {
            let _ = store::write_private(&path, &Value::from(joined.split_off(skip)).to_string());
        }
    }

    /// Runs `work` as the one thing in progress.
    fn begin(&self) -> Result<PathBuf, String> {
        let mut state = self.lock();
        // Read under the lock, so the project cannot change in between.
        let root = self.project().ok_or("open a project first")?;
        if state.busy {
            return Err("a task is already running".into());
        }
        state.busy = true;
        *self.stop.lock().expect("not poisoned") = Arc::default();
        state.version += 1;
        self.changed.notify_all();
        Ok(root)
    }

    fn end(&self, root: &Path) {
        self.save_events(root);
        let mut state = self.lock();
        state.busy = false;
        state.version += 1;
        self.changed.notify_all();
    }
}

fn read_events(root: &Path) -> Vec<Value> {
    store::current_chat(root)
        .and_then(|id| store::chat_events_path(root, &id))
        .ok()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn recent_projects() -> Vec<String> {
    let settings = store::web_settings();
    let list = settings["recent"].as_array().cloned().unwrap_or_default();
    list.iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .filter(|p| Path::new(p).is_dir())
        .collect()
}

fn folder_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

/// A new folder for a project, named by the person.
fn new_project(name: &str) -> Result<PathBuf, String> {
    let name = name.trim();
    let safe = !name.is_empty()
        && name.chars().count() <= 60
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || " -_.\u{200c}".contains(c));
    if !safe {
        return Err("use letters, digits, spaces, - and _ in the name".into());
    }
    let path = store::projects_dir()?.join(name);
    fs::create_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

fn info(shared: &Shared, preview_port: u16) -> Value {
    let project = shared.project();
    let defaults = store::defaults();
    let providers: Vec<Value> = providers::all()
        .iter()
        .map(|p| {
            let connected = match p.protocol {
                tl_agent::providers::Protocol::Codex
                | tl_agent::providers::Protocol::ClaudeCode => accounts::connected(&p.id),
                _ => p.key_env.is_none() || store::key(p).is_some(),
            };
            json!({"id": p.id, "name": p.name, "needsKey": p.key_env.is_some(),
                   "connected": connected, "model": p.model})
        })
        .collect();
    let checkpoints = project
        .as_deref()
        .and_then(|root| Checkpoints::new(root, &store::data_dir().ok()?).ok());
    let projects: Vec<Value> = recent_projects()
        .iter()
        .map(|p| json!({"path": p, "name": folder_name(p)}))
        .collect();
    let state = shared.lock();
    let running = state.dev.as_ref().is_some_and(dev::Dev::running);
    let dev_url = state
        .dev
        .as_ref()
        .and_then(|d| d.url.lock().expect("not poisoned").clone());
    json!({
        "lang": store::web_settings()["lang"],
        "theme": store::web_settings()["theme"],
        "fallback": store::web_settings()["fallback"] != "off",
        "turns": prefs::limits().turns.to_string(),
        "tokens": prefs::limits().tokens.to_string(),
        "desktop": shared.shell.get().is_some(),
        "chat": project.as_deref().and_then(|root| store::current_chat(root).ok()),
        "chats": project.as_deref().map(|root| store::chats(root).into_iter()
            .map(|(id, title)| json!({"id": id, "title": title})).collect::<Vec<_>>()),
        "project": project.as_deref().map(|p| {
            let path = p.to_string_lossy().into_owned();
            json!({"name": folder_name(&path), "path": path})
        }),
        "projects": projects,
        "projectsDir": store::projects_dir().ok(),
        "providers": providers,
        "provider": defaults.provider,
        "model": defaults.model,
        "previewUrl": format!("http://127.0.0.1:{preview_port}/"),
        "hasPage": project.as_deref().is_some_and(|p| p.join("index.html").is_file()),
        "dev": {"available": project.as_deref().and_then(dev::command_for),
                "running": running, "url": dev_url},
        "canUndo": checkpoints.as_ref().is_some_and(|c| !c.list().is_empty()),
        "canRedo": checkpoints.as_ref().is_some_and(Checkpoints::can_redo),
        "busy": state.busy,
        "canPublish": project.as_deref().and_then(tl_agent::site::site_root).is_some(),
    })
}

/// New events and the present state, waiting a while if there is nothing new.
fn events(shared: &Shared, epoch: u64, after: usize, version: u64, asked: u64) -> Value {
    let started = Instant::now();
    let mut state = shared.lock();
    loop {
        let same = state.epoch == epoch && state.version == version;
        let waiting = state.ask.as_ref().map(|(id, _)| *id);
        let waiting = waiting
            .or(state.question.as_ref().map(|(id, ..)| *id))
            .unwrap_or(0);
        if !same || state.events.len() > after || waiting != asked || started.elapsed() >= POLL {
            break;
        }
        state = shared
            .changed
            .wait_timeout(state, POLL - started.elapsed())
            .expect("not poisoned")
            .0;
    }
    let from = if state.epoch == epoch {
        after.min(state.events.len())
    } else {
        0
    };
    json!({
        "project": shared.project(),
        "epoch": state.epoch,
        "version": state.version,
        "from": from,
        "events": state.events[from..],
        "busy": state.busy,
        "ask": state.ask.as_ref().map(|(id, command)| json!({"id": id, "command": command})),
        "question": state.question.as_ref()
            .map(|(id, text, options)| json!({"id": id, "text": text, "options": options})),
    })
}

fn act(shared: &Arc<Shared>, preview_port: u16, path: &str, body: Value) -> Result<Value, String> {
    let text = |key: &str| body[key].as_str().unwrap_or_default().to_string();
    match path {
        "/api/info" => return Ok(info(shared, preview_port)),
        "/api/events" => {
            let number = |key: &str| body[key].as_u64().unwrap_or(0);
            return Ok(events(
                shared,
                number("epoch"),
                number("after") as usize,
                number("version"),
                number("ask"),
            ));
        }
        "/api/task" => {
            let task = text("text");
            if task.trim().is_empty() {
                return Err("nothing to do".into());
            }
            let root = shared.begin()?;
            shared.push(json!({"t": "user", "text": task}));
            let shared = shared.clone();
            std::thread::spawn(move || {
                if let Err(why) = worker::run(&shared, &root, &task) {
                    shared.push(json!({"t": "error", "text": why}));
                }
                shared.end(&root);
            });
        }
        "/api/answer" => {
            let mut state = shared.lock();
            let Some((id, command)) = state.ask.clone() else {
                return Err("nothing is waiting".into());
            };
            if body["id"].as_u64() != Some(id) {
                return Err("that question has passed".into());
            }
            if text("answer") == "always"
                && let Some(root) = shared.project()
            {
                store::allow(&root, &command)?;
            }
            state.answer = Some(text("answer") != "no");
            shared.changed.notify_all();
        }
        "/api/reply" => {
            let mut state = shared.lock();
            let waiting = state.question.as_ref().map(|(id, ..)| *id);
            if waiting.is_none() || body["id"].as_u64() != waiting {
                return Err("that question has passed".into());
            }
            state.reply = Some(text("answer").trim().chars().take(2000).collect());
            shared.changed.notify_all();
        }
        "/api/stop" => shared.halt(),
        "/api/tools" => return toolbox::act(&body, shared.project().as_deref()),
        "/api/chat" if !text("title").is_empty() => {
            let root = shared.project().ok_or("open a project first")?;
            store::name_chat(&root, &text("id"), &text("title"))?;
            shared.touch();
        }
        "/api/chat" => shared.chat(&text("id"), &text("delete"))?,
        "/api/router" => {
            let jev_key = text("jevKey");
            if !jev_key.trim().is_empty() {
                store::save_key(&decide::jev_account().id, jev_key.trim())?;
            }
            if body["config"].is_object() {
                router::configure(&body["config"])?;
            }
            let mut state = router::state();
            state["jevKey"] = store::key(&decide::jev_account()).is_some().into();
            return Ok(state);
        }
        "/api/update" => {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?;
            let current = env!("CARGO_PKG_VERSION");
            let found = runtime.block_on(tl_agent::updates::check(current))?;
            return Ok(json!({"current": current,
                "newer": found.map(|(version, url)| json!({"version": version, "url": url}))}));
        }
        "/api/permissions" => {
            let root = shared.project().ok_or("open a project first")?;
            return prefs::permissions(&root, &text("remove"));
        }
        "/api/reveal" => {
            let root = shared.project().ok_or("open a project first")?;
            prefs::reveal(&root, &text("path"))?;
        }
        "/api/attach" => {
            let root = shared.project().ok_or("open a project first")?;
            let path = files::attach(&root, &text("name"), &text("data"))?;
            return Ok(json!({"path": path}));
        }
        "/api/undo" | "/api/redo" => {
            let root = shared.begin()?;
            let done = store::data_dir()
                .and_then(|data| Checkpoints::new(&root, &data))
                .and_then(|c| {
                    if path == "/api/undo" {
                        c.undo()
                    } else {
                        c.redo()
                    }
                });
            if let Ok(done) = &done {
                shared.push(json!({"t": path.trim_start_matches("/api/"),
                    "restored": done.written, "removed": done.removed}));
            }
            shared.end(&root);
            done?;
        }
        "/api/offers" => return Ok(offers::list(body["refresh"] == true)),
        "/api/trial" => {
            let provider = providers::find(&text("provider"))?;
            let model = text("model").trim().to_string();
            if model.is_empty() {
                return Err("choose a model".into());
            }
            return models::test(&provider, &model);
        }
        "/api/trials" => return Ok(store::trials()),
        "/api/connect" => {
            let provider = offers::adopt(&text("provider"))?;
            let key = text("key").trim().to_string();
            let mut kept = None;
            if provider.key_env.is_some() {
                if !key.is_empty() {
                    if key.contains(char::is_whitespace) {
                        return Err("that is not a key".into());
                    }
                    // Where listing models needs the key, this shows at once that
                    // a wrong one is wrong.
                    list_models(&provider, Some(&key))?;
                    kept = Some(store::save_key(&provider.id, &key)?);
                } else if store::key(&provider).is_none() {
                    return Err("enter the key".into());
                }
            }
            let model = Some(text("model"))
                .filter(|m| !m.is_empty())
                .or_else(|| provider.model.clone());
            store::save_defaults(&store::Defaults {
                provider: Some(provider.id),
                model,
            })?;
            shared.touch();
            return Ok(json!({"kept": kept}));
        }
        "/api/models" => {
            let provider = providers::find(&text("provider"))?;
            let key = Some(text("key"))
                .filter(|k| !k.trim().is_empty())
                .or_else(|| store::key(&provider));
            let (models, mut free) = list_models(&provider, key.as_deref())?;
            // What the provider says, and what the database says of those it
            // lists.
            free.extend(offers::free_models(&provider.id));
            free.retain(|id| models.contains(id));
            free.sort();
            free.dedup();
            return Ok(json!({"models": models, "free": free}));
        }
        "/api/settings" => {
            let mut settings = store::web_settings();
            let allowed: [(&str, &[&str]); 5] = [
                ("lang", &["fa", "en"]),
                ("theme", &["system", "light", "dark"]),
                ("fallback", &["on", "off"]),
                ("turns", &["10", "24", "40", "100"]),
                ("tokens", &["200000", "1000000", "2000000", "5000000"]),
            ];
            for (name, values) in allowed {
                let value = text(name);
                if value.is_empty() {
                    continue;
                }
                if !values.contains(&value.as_str()) {
                    return Err(format!("unknown {name}"));
                }
                settings[name] = value.into();
            }
            store::save_web_settings(&settings)?;
            shared.touch();
        }
        "/api/project" => {
            let path = match body["new"].as_str() {
                Some(name) => new_project(name)?,
                None => PathBuf::from(text("path")),
            };
            shared.open(&path)?;
        }
        "/api/dev" => {
            let root = shared.project().ok_or("open a project first")?;
            let old = shared.lock().dev.take();
            drop(old);
            if body["start"].as_bool() == Some(true) {
                // With nothing to confine it, the script runs only once the
                // person has seen what it does.
                if !sandbox::available(&root) && body["confirmed"].as_bool() != Some(true) {
                    return Ok(json!({"confirm": dev::script(&root)}));
                }
                let seen = shared.clone();
                let dev = dev::Dev::start(&root, move || seen.touch())?;
                let replaced = shared.lock().dev.replace(dev);
                drop(replaced);
            }
            shared.touch();
        }
        _ => return ide::act(shared, path, &body),
    }
    Ok(json!({}))
}

/// All the models, and those the provider prices at nothing.
fn list_models(
    provider: &providers::Provider,
    key: Option<&str>,
) -> Result<(Vec<String>, Vec<String>), String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?
        .block_on(providers::priced_models(provider, key))
}

fn answer(shared: &Arc<Shared>, ports: (u16, u16), mut request: Request) {
    let (port, preview_port) = ports;
    if !preview::host_is_local(&request, port) {
        let _ = request.respond(Response::empty(403));
        return;
    }
    let path = request.url().split('?').next().unwrap_or("/").to_string();
    // The page may frame the preview and the project's own server, nothing else.
    // The editor and the terminal style themselves as they go; scripts still
    // come only from this program.
    let policy = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-src http://127.0.0.1:* http://localhost:*; frame-ancestors 'none'; \
                  base-uri 'none'; form-action 'none'";
    let send = |request: Request, status: u16, kind: &str, body: Vec<u8>| {
        let _ = request.respond(
            Response::from_data(body)
                .with_status_code(status)
                .with_header(header("Content-Type", kind))
                .with_header(header("Content-Security-Policy", policy))
                .with_header(header("X-Content-Type-Options", "nosniff"))
                .with_header(header("Referrer-Policy", "no-referrer"))
                .with_header(header("Cache-Control", "no-store")),
        );
    };
    // The browser coming back from a sign-in; its state is what lets it in.
    if *request.method() == Method::Get
        && let Some(words) = accounts::callback(request.url())
    {
        shared.touch();
        return send(
            request,
            200,
            "text/plain; charset=utf-8",
            words.into_bytes(),
        );
    }
    if *request.method() == Method::Get {
        let file = match path.as_str() {
            "/" => Some((PAGE.as_bytes(), "index.html")),
            "/app.js" => Some((SCRIPT.as_bytes(), "app.js")),
            "/app.css" => Some((STYLE.as_bytes(), "app.css")),
            "/ide.js" => Some((IDE.as_bytes(), "ide.js")),
            "/tools.js" => Some((TOOLS.as_bytes(), "tools.js")),
            "/offers.js" => Some((OFFERS.as_bytes(), "offers.js")),
            "/chats.js" => Some((CHATS.as_bytes(), "chats.js")),
            "/prefs.js" => Some((PREFS.as_bytes(), "prefs.js")),
            "/router.js" => Some((ROUTER.as_bytes(), "router.js")),
            "/accounts.js" => Some((ACCOUNTS.as_bytes(), "accounts.js")),
            "/markdown.js" => Some((MARKDOWN.as_bytes(), "markdown.js")),
            "/vendor.js" => Some((VENDOR, "vendor.js")),
            "/vendor.css" => Some((VENDOR_STYLE.as_bytes(), "vendor.css")),
            "/vendor-licences.txt" => Some((VENDOR_LICENCES.as_bytes(), "licences.txt")),
            "/vazirmatn.woff2" => Some((FONT, "font.woff2")),
            "/vazirmatn-OFL.txt" => Some((FONT_LICENCE.as_bytes(), "licence.txt")),
            _ => None,
        };
        return match file {
            Some((content, name)) => {
                let kind = tl_agent::site::content_type(name);
                if name == "vendor.js" {
                    let _ = request.respond(
                        Response::from_data(content)
                            .with_header(header("Content-Type", kind))
                            .with_header(header("Content-Encoding", "gzip"))
                            .with_header(header("X-Content-Type-Options", "nosniff")),
                    );
                } else {
                    send(request, 200, kind, content.to_vec());
                }
            }
            None => send(request, 404, "text/plain", Vec::new()),
        };
    }
    // A header of our own, which another site cannot send without permission.
    let allowed = *request.method() == Method::Post
        && request
            .headers()
            .iter()
            .any(|h| h.field.equiv("X-TL-Token") && h.value.as_str() == shared.token);
    if !allowed {
        return send(request, 403, "text/plain", Vec::new());
    }
    let mut body = String::new();
    if request
        .as_reader()
        .take(MAX_BODY)
        .read_to_string(&mut body)
        .is_err()
    {
        return send(request, 400, "text/plain", Vec::new());
    }
    let body = serde_json::from_str(&body).unwrap_or(Value::Null);
    if path == "/api/publish" {
        let zip = shared
            .project()
            .ok_or_else(|| "open a project first".to_string())
            .and_then(|root| tl_agent::publish::package(&root));
        return match zip {
            Ok(bytes) => send(request, 200, "application/zip", bytes),
            Err(why) => {
                let reply = json!({"error": why}).to_string();
                send(request, 400, "application/json", reply.into_bytes());
            }
        };
    }
    // Needs to know its own address, for the way back.
    let answer = match path.as_str() {
        "/api/accounts" => accounts::act(&body, port),
        _ => act(shared, preview_port, &path, body),
    };
    let (status, reply) = match answer {
        Ok(reply) => (200, reply),
        Err(why) => (400, json!({"error": why})),
    };
    send(
        request,
        status,
        "application/json",
        reply.to_string().into_bytes(),
    );
}

/// A running page: where to open it, and the thread serving it.
pub struct Running {
    pub url: String,
    shared: Arc<Shared>,
    server: std::thread::JoinHandle<()>,
}

fn token() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn start(project: Option<PathBuf>, options: Options, port: u16) -> Result<Running, String> {
    let root: preview::Root = Arc::default();
    let preview_port = preview::start(root.clone())?;
    let server = Server::http(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let port = server.server_addr().to_ip().ok_or("no port")?.port();
    tl_agent::sandbox::keep_closed(port);
    tl_agent::sandbox::keep_closed(preview_port);
    let shared = Arc::new(Shared {
        shell: OnceLock::new(),
        terminals: Default::default(),
        servers: Mutex::default(),
        contexts: Mutex::default(),
        state: Mutex::default(),
        changed: Condvar::new(),
        stop: Mutex::default(),
        root,
        base: options,
        token: token()?,
    });
    // The project asked for, else the one used last.
    match project {
        Some(path) => shared.open(&path)?,
        None => {
            if let Some(last) = recent_projects().first() {
                shared.open(Path::new(last))?;
            }
        }
    }
    // The token is in the part of the address that is never sent to a server.
    let url = format!("http://127.0.0.1:{port}/#{}", shared.token);
    let serving = shared.clone();
    let server = std::thread::spawn(move || {
        for request in server.incoming_requests() {
            let shared = serving.clone();
            // A long poll waits, so each request has its own thread.
            std::thread::spawn(move || answer(&shared, (port, preview_port), request));
        }
    });
    Ok(Running {
        url,
        shared,
        server,
    })
}

/// Waits for Ctrl+C, a request to end, or the terminal window closing.
async fn interrupted() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut end = signal(SignalKind::terminate())?;
        let mut hangup = signal(SignalKind::hangup())?;
        tokio::select! {
            done = tokio::signal::ctrl_c() => done,
            _ = end.recv() => Ok(()),
            _ = hangup.recv() => Ok(()),
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await
}

/// Opens the person's browser; if that fails, the printed address still works.
fn open_browser(url: &str) {
    let (program, first): (&str, &[&str]) = if cfg!(windows) {
        ("cmd", &["/C", "start", ""])
    } else if cfg!(target_os = "macos") {
        ("open", &[])
    } else {
        ("xdg-open", &[])
    };
    let _ = std::process::Command::new(program)
        .args(first)
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

fn stop_everything(shared: &Shared) {
    shared.halt();
    let until = Instant::now() + Duration::from_secs(5);
    while shared.lock().busy && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    let dev = shared.lock().dev.take();
    drop(dev);
    shared.terminals.close_all();
    shared.servers.lock().expect("not poisoned").clear();
}

impl Running {
    pub fn attach(&self, shell: Shell) {
        // Set once, by the one window there is.
        let _ = self.shared.shell.set(shell);
    }

    /// Stops the task and the project's server.
    pub fn halt(&self) {
        stop_everything(&self.shared);
    }

    /// Serves until the program is interrupted.
    pub fn serve(self, browse: bool) -> Result<(), String> {
        // Serving goes on even if nobody is reading what is printed.
        let _ = writeln!(
            std::io::stdout(),
            "TL Studio: {}\nPress Ctrl+C to stop.",
            self.url
        );
        if browse {
            open_browser(&self.url);
        }
        // Commands and the project's server run in process groups of their
        // own, so they would outlive this program unless stopped here.
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            if let Ok(runtime) = runtime
                && runtime.block_on(interrupted()).is_ok()
            {
                stop_everything(&shared);
                std::process::exit(0);
            }
        });
        self.server.join().map_err(|_| "the server stopped".into())
    }
}
