//! What the editor, the terminal and the panels ask for.

use super::{Shared, files, list_models};
use crate::store;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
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
