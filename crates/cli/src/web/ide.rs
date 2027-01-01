//! What the editor, the terminal and the panels ask for.

use super::{Shared, files, git, intel, list_models, search};
use crate::store;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tl_agent::checkpoint::Checkpoints;
use tl_agent::{lsp, providers, sandbox};

/// Syntax errors in what is in the editor now, saved or not.
fn check(path: &str, content: &str) -> Value {
    if path.ends_with(".json") {
        let found = serde_json::from_str::<Value>(content).err().map(|e| {
            let (line, column) = (e.line().max(1), e.column().max(1));
            json!({"line": line, "column": column, "end_line": line,
                   "end_column": column + 1, "message": e.to_string()})
        });
        // A project may keep comments in its settings files.
        let commented = path.contains("tsconfig") || content.contains("//");
        return json!({"errors": found.filter(|_| !commented).into_iter().collect::<Vec<_>>()});
    }
    json!({"errors": tl_memory::syntax_errors(path, content)})
}

/// What an installed language server says about one saved file.
fn diagnose(root: &Path, path: &str, confirmed: bool) -> Result<Value, String> {
    files::inside(root, path)?;
    let Some(server) = lsp::server_for(path) else {
        return Ok(json!({"text": "", "none": true}));
    };
    let Some(program) = lsp::installed(server.command) else {
        return Ok(json!({"text": "", "install": server.install}));
    };
    // It may load code of the project, so with nothing to confine it the
    // person says first.
    let confined = sandbox::available(root);
    if !confined && !confirmed {
        return Ok(json!({"confirm": server.command}));
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let text = runtime.block_on(lsp::diagnostics(
        &program,
        server.args,
        server.language,
        root,
        path,
        confined,
    ))?;
    Ok(json!({"text": text}))
}

/// How much the model that answered can hold, asked once from its provider.
fn context_length(shared: &Shared, model: &str) -> Option<u64> {
    let mut provider = providers::find(&store::defaults().provider?).ok()?;
    // Where the person pointed the program elsewhere, ask there.
    if let Some(url) = &shared.base.base_url {
        provider.base_url = url.clone();
    }
    let name = format!("{}/{model}", provider.id);
    let known = shared
        .contexts
        .lock()
        .expect("not poisoned")
        .get(&name)
        .copied();
    if let Some(known) = known {
        return known;
    }
    let key = store::key(&provider);
    let found = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?
        .block_on(providers::context_length(&provider, key.as_deref(), model));
    // A provider that lists its models but not this one will not later either.
    if found.is_some() || list_models(&provider, key.as_deref()).is_ok() {
        shared
            .contexts
            .lock()
            .expect("not poisoned")
            .insert(name, found);
    }
    found
}

/// Runs something that changes many files, with the agent kept out and a
/// checkpoint before it, so "Undo" takes it back.
fn undoably<T>(shared: &Shared, run: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    let root = shared.begin()?;
    let done = (|| {
        let checkpoints = Checkpoints::new(&root, &store::data_dir()?)?;
        let (checkpoint, before) = checkpoints.take()?;
        let done = run(&root);
        // Nothing changed: "Undo" should still mean the task before.
        if checkpoints.changes(&before).is_ok_and(|c| c.is_empty()) {
            checkpoints.forget(&checkpoint);
        }
        done
    })();
    shared.end(&root);
    done
}

fn how(body: &Value) -> search::How {
    search::How {
        regex: body["regex"] == true,
        case: body["case"] == true,
        word: body["word"] == true,
    }
}

pub(super) fn act(shared: &Shared, path: &str, body: &Value) -> Result<Value, String> {
    let text = |key: &str| body[key].as_str().unwrap_or_default().to_string();
    let number = |key: &str| body[key].as_u64().unwrap_or(0);
    let project = || {
        shared
            .project()
            .ok_or_else(|| "open a project first".to_string())
    };
    // While the agent works the files are its own: a save now would be taken
    // for its work, and undone with it.
    let writable = || -> Result<PathBuf, String> {
        if shared.lock().busy {
            return Err("wait until the agent finishes, or stop it".into());
        }
        project()
    };
    match path {
        "/api/files" => Ok(files::list(&project()?)),
        "/api/read" => files::read(&project()?, &text("path")),
        "/api/write" => {
            let saved = files::write(
                &writable()?,
                &text("path"),
                &text("content"),
                body["mark"].as_str(),
            )?;
            shared.touch();
            Ok(saved)
        }
        "/api/create" => {
            files::create(&writable()?, &text("path"), body["dir"] == true)?;
            shared.touch();
            Ok(json!({}))
        }
        "/api/rename" => {
            files::rename(&writable()?, &text("from"), &text("to"))?;
            shared.touch();
            Ok(json!({}))
        }
        "/api/delete" => {
            files::delete(&writable()?, &text("path"))?;
            shared.touch();
            Ok(json!({}))
        }
        "/api/search" => search::search(&project()?, &text("query"), how(body)),
        "/api/replace" => {
            let paths: Vec<String> = body["paths"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| p.as_str().map(str::to_string))
                .collect();
            let count = undoably(shared, |root| {
                search::replace(root, &text("query"), how(body), &text("with"), &paths)
            })?;
            Ok(json!({"count": count}))
        }
        "/api/git/status" => git::status(&project()?),
        "/api/git/diff" => git::act(&project()?, "diff", body),
        "/api/git/show" => git::act(&project()?, "show", body),
        // Thrown away by mistake, it comes back with "Undo".
        "/api/git/discard" => undoably(shared, |root| git::act(root, "discard", body)),
        _ if path.starts_with("/api/git/") => {
            let done = git::act(&writable()?, &path["/api/git/".len()..], body);
            shared.touch();
            done
        }
        _ if path.starts_with("/api/intel/") => {
            intel::act(shared, &project()?, &path["/api/intel/".len()..], body)
        }
        "/api/check" => Ok(check(&text("path"), &text("content"))),
        "/api/diagnose" => diagnose(&project()?, &text("path"), body["confirmed"] == true),
        "/api/problems" => Ok(json!({"problems": tl_memory::problems(&project()?)})),
        "/api/folders" => files::folders(&text("path")),
        "/api/pick" => {
            let Some(shell) = shared.shell.get() else {
                return Ok(json!({"browse": true}));
            };
            if let Some(chosen) = (shell.pick_folder)() {
                shared.open(&chosen)?;
                return Ok(json!({"opened": true}));
            }
            Ok(json!({"opened": false}))
        }
        "/api/devtools" => {
            let shell = shared.shell.get().ok_or("press F12 in your browser")?;
            (shell.devtools)();
            Ok(json!({}))
        }
        "/api/model-info" => Ok(json!({"context": context_length(shared, &text("model"))})),
        "/api/term/open" => {
            let id = shared
                .terminals
                .start(&project()?, number("cols"), number("rows"))?;
            Ok(json!({"id": id}))
        }
        "/api/term/read" => shared.terminals.read(number("id"), number("after")),
        "/api/term/write" => {
            shared.terminals.write(number("id"), &text("data"))?;
            Ok(json!({}))
        }
        "/api/term/resize" => {
            shared
                .terminals
                .resize(number("id"), number("cols"), number("rows"))?;
            Ok(json!({}))
        }
        "/api/term/close" => {
            shared.terminals.close(number("id"));
            Ok(json!({}))
        }
        _ => Err("unknown request".into()),
    }
}
