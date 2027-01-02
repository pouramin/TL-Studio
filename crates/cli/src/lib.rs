//! The `tls` command, and the same web page for the desktop shell to show.

mod agent;
mod mcp;
mod store;
mod web;

use std::path::PathBuf;
use std::process::ExitCode;
use tl_agent::tools::Toolbox;
use tl_memory::{Index, render};

const USAGE: &str = "tls - TL Studio project memory

usage: tls [--root DIR] <command>
  index                   update the index
  find <name>             find symbols
  outline <file>          list the symbols of a file
  callers <name> [depth]  what calls a function
  mcp [--edits]           serve these as MCP tools over stdio; --edits adds edit_lines
  web                     work in the browser (also what no command does)
  publish [FILE.zip]      pack the web app for a hosting service
  problems                contradictions between parts of the project
  deps PATH               what a file imports, and who imports it
  run <task>, chat        work with the agent (see `run --help`)
  providers, connect, disconnect, models
  check, undo, redo       verify the project, or take back the last task";

/// The command line program.
pub fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

pub use web::Shell;

/// The web page served for a window of our own rather than a browser.
pub struct Desktop(web::Running);

impl Desktop {
    /// Call before anything else starts a thread: it may change the
    /// environment.
    pub fn start() -> Result<Self, String> {
        shell_path();
        store::load_added_providers();
        Ok(Self(agent::web_running(None, &[])?.0))
    }

    /// Where the page is, token included.
    pub fn url(&self) -> &str {
        &self.0.url
    }

    /// Lends the page what only a window of our own can do.
    pub fn attach(&self, shell: Shell) {
        self.0.attach(shell);
    }

    /// Stops the task and the project's server, which would outlive us.
    pub fn stop(&self) {
        self.0.halt();
    }
}

/// A program opened from the desktop, not a terminal, gets a short PATH on
/// macOS and some Linux desktops, without Node and the like. Ask the person's
/// shell for theirs.
fn shell_path() {
    if cfg!(windows) {
        return;
    }
    let Some(shell) = std::env::var_os("SHELL") else {
        return;
    };
    let mut child = match std::process::Command::new(shell)
        .args(["-lc", "printf '\\n%s' \"$PATH\""])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return,
    };
    // A start-up file that waits for something must not hold us.
    for _ in 0..100 {
        if !matches!(child.try_wait(), Ok(None)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    if !matches!(child.try_wait(), Ok(Some(status)) if status.success()) {
        let _ = child.kill();
        return;
    }
    let mut out = String::new();
    if let Some(mut pipe) = child.stdout.take() {
        let _ = std::io::Read::read_to_string(&mut pipe, &mut out);
    }
    // Start-up files may print; ours is the last line.
    if let Some(path) = out.lines().last().filter(|p| p.contains('/')) {
        // Only one thread runs this early.
        unsafe { std::env::set_var("PATH", path) };
    }
}

fn run(mut args: Vec<String>) -> Result<(), String> {
    store::load_added_providers();
    let mut root = PathBuf::from(".");
    let mut chosen = None;
    if args.first().is_some_and(|a| a == "--root") {
        if args.len() < 2 {
            return Err(USAGE.into());
        }
        root = PathBuf::from(args.remove(1));
        chosen = Some(root.clone());
        args.remove(0);
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let fail = |e: tl_memory::Error| e.to_string();
    let open = || Index::open(&root).map_err(fail);
    let fresh = || -> Result<Index, String> {
        let mut index = open()?;
        index.refresh().map_err(fail)?;
        Ok(index)
    };

    match args.as_slice() {
        [
            name @ ("run" | "chat" | "connect" | "disconnect" | "models" | "providers" | "check"
            | "undo" | "redo"),
            rest @ ..,
        ] => {
            let rest: Vec<String> = rest.iter().map(|a| a.to_string()).collect();
            if rest.iter().any(|a| a == "--help") {
                println!("{}", agent::USAGE);
                return Ok(());
            }
            match *name {
                "connect" => agent::connect(&rest)?,
                "disconnect" => agent::disconnect(&rest)?,
                "models" => agent::models(&rest)?,
                "providers" => agent::providers(),
                "check" => agent::check(&root, &rest)?,
                "undo" => agent::undo(&root, false)?,
                "redo" => agent::undo(&root, true)?,
                _ => agent::command(&root, &rest, *name == "chat")?,
            }
        }
        [] => agent::web(chosen, &[])?,
        ["publish", rest @ ..] => {
            let rest: Vec<String> = rest.iter().map(|a| a.to_string()).collect();
            agent::publish(&root, &rest)?;
        }
        ["web", rest @ ..] => {
            let rest: Vec<String> = rest.iter().map(|a| a.to_string()).collect();
            agent::web(chosen, &rest)?;
        }
        ["problems"] => {
            print!("{}", render::problems(&tl_memory::problems(&root)));
        }
        ["deps", path] => {
            let path = path.replace('\\', "/");
            let found = tl_memory::dependencies(&root, path.trim_start_matches("./"));
            print!("{}", render::dependencies(&found));
        }
        ["index"] => {
            let r = open()?.refresh().map_err(fail)?;
            println!(
                "{} files, {} updated, {} removed, {} skipped",
                r.files, r.updated, r.removed, r.skipped
            );
        }
        ["find", query] => print!(
            "{}",
            render::symbols(
                &fresh()?.find(query, 30).map_err(fail)?,
                "No symbol matches.\n"
            )
        ),
        ["outline", path] => print!(
            "{}",
            render::symbols(&fresh()?.outline(path).map_err(fail)?, "No symbols.\n")
        ),
        ["callers", name, rest @ ..] => {
            let depth = match rest {
                [] => 1,
                [d] => d.parse::<usize>().map_err(|_| USAGE)?.clamp(1, 5),
                _ => return Err(USAGE.into()),
            };
            let result = fresh()?.callers(name, depth, 100).map_err(fail)?;
            print!("{}", render::callers(name, &result));
            print!(
                "{}",
                render::mentions(&tl_memory::mentions(&root, name, 15))
            );
        }
        ["mcp", flags @ ..] => {
            let editor = match flags {
                [] => None,
                ["--edits"] => Some(Toolbox::open(&root, Box::new(|_| false))?),
                _ => return Err(USAGE.into()),
            };
            let mut index = open()?;
            mcp::serve(
                &mut index,
                editor.as_ref(),
                std::io::stdin().lock(),
                std::io::stdout().lock(),
            )
            .map_err(|e| e.to_string())?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
