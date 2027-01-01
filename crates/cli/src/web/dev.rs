//! The project's own development server (`npm run dev`), for apps that cannot
//! be shown as plain files.

use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use tl_agent::{sandbox, tools};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::oneshot;

fn find_script(root: &Path) -> Option<(&'static str, String)> {
    let manifest = std::fs::read_to_string(root.join("package.json")).ok()?;
    let manifest: serde_json::Value = serde_json::from_str(&manifest).ok()?;
    ["dev", "start"].into_iter().find_map(|name| {
        let text = manifest["scripts"][name].as_str()?;
        Some((name, text.to_string()))
    })
}

/// What the development server's command actually runs.
pub fn script(root: &Path) -> String {
    command_for(root).map_or_else(String::new, |line| tools::described(&line, &line, root))
}

/// The command that starts the project's development server, if it has one.
pub fn command_for(root: &Path) -> Option<String> {
    let (script, _) = find_script(root)?;
    let has = |name: &str| root.join(name).exists();
    let manager = if has("pnpm-lock.yaml") {
        "pnpm"
    } else if has("yarn.lock") {
        "yarn"
    } else if has("bun.lockb") || has("bun.lock") {
        "bun"
    } else {
        "npm"
    };
    Some(format!("{manager} run {script}"))
}

/// The first address on this machine in a line of output.
fn address(line: &str) -> Option<String> {
    // Terminal colour codes sit in the middle of the address.
    let mut plain = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for end in chars.by_ref() {
                if end.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            plain.push(c);
        }
    }
    for host in ["localhost", "127.0.0.1", "0.0.0.0", "[::1]"] {
        let start = format!("http://{host}:");
        if let Some(at) = plain.find(&start) {
            let port: String = plain[at + start.len()..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            if !port.is_empty() {
                let host = match host {
                    "0.0.0.0" => "127.0.0.1",
                    "[::1]" => "localhost",
                    other => other,
                };
                return Some(format!("http://{host}:{port}/"));
            }
        }
    }
    None
}

pub struct Dev {
    /// Dropped to ask the server to stop.
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
    pub url: Arc<Mutex<Option<String>>>,
}

fn spawn(root: &Path, line: &str) -> std::io::Result<Child> {
    let (shell, flag) = if cfg!(windows) {
        ("cmd", "/C")
    } else {
        ("sh", "-c")
    };
    let prepare = |command: &mut Command| {
        command
            .current_dir(tools::plain(root))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .env("BROWSER", "none")
            .env("NoDefaultCurrentDirectoryInExePath", "1")
            .env("HOST", "127.0.0.1");
        for (name, _) in std::env::vars_os() {
            if tools::is_private_name(&name.to_string_lossy()) {
                command.env_remove(name);
            }
        }
        #[cfg(windows)]
        command.creation_flags(tl_agent::tools::NO_WINDOW);
        #[cfg(unix)]
        command.process_group(0);
    };
    if sandbox::available(root) {
        sandbox::spawn(shell, &[flag, line], root, false, prepare)
    } else {
        let mut command = Command::new(shell);
        command.args([flag, line]);
        prepare(&mut command);
        command.spawn()
    }
}

/// Reads a pipe to its end, so the server never blocks on a full one.
async fn watch(
    pipe: impl AsyncRead + Unpin,
    url: Arc<Mutex<Option<String>>>,
    found: Arc<dyn Fn() + Send + Sync>,
) {
    let mut lines = BufReader::new(pipe).split(b'\n');
    while let Ok(Some(line)) = lines.next_segment().await {
        let seen = address(&String::from_utf8_lossy(&line));
        let mut url = url.lock().expect("not poisoned");
        if url.is_none() && seen.is_some() {
            *url = seen;
            drop(url);
            found();
        }
    }
}

impl Dev {
    /// Starts the server, confined without outgoing network where possible.
    /// `found` is called when its address is known and when it ends.
    pub fn start(root: &Path, found: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        let line = command_for(root).ok_or("this project has no dev script")?;
        let root = root.to_path_buf();
        let url = Arc::new(Mutex::new(None));
        let seen = url.clone();
        let (stop, stopped) = oneshot::channel::<()>();
        let (started, start) = std::sync::mpsc::channel();
        let found: Arc<dyn Fn() + Send + Sync> = Arc::new(found);
        let thread = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let runtime = match runtime {
                Ok(runtime) => runtime,
                Err(e) => return drop(started.send(Err(e.to_string()))),
            };
            runtime.block_on(async move {
                let mut child = match spawn(&root, &line) {
                    Ok(child) => child,
                    Err(e) => return drop(started.send(Err(e.to_string()))),
                };
                let _ = started.send(Ok(()));
                let pid = child.id();
                let out = child.stdout.take().expect("piped");
                let err = child.stderr.take().expect("piped");
                let reading = async {
                    let _ = tokio::join!(
                        watch(out, seen.clone(), found.clone()),
                        watch(err, seen.clone(), found.clone()),
                        child.wait()
                    );
                };
                tokio::select! {
                    () = reading => {}
                    _ = stopped => {}
                }
                // The shell's children are the actual server.
                if let Some(pid) = pid {
                    tools::kill_group(pid);
                }
                *seen.lock().expect("not poisoned") = None;
                found();
            });
        });
        start.recv().map_err(|e| e.to_string())??;
        Ok(Self {
            stop: Some(stop),
            thread: Some(thread),
            url,
        })
    }

    pub fn running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for Dev {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(thread) = self.thread.take() {
            // The thread only ends the processes and returns.
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_is_read_through_colour_codes() {
        let line = "  ➜  Local:   \u{1b}[36mhttp://localhost:\u{1b}[1m5173\u{1b}[22m/\u{1b}[39m";
        assert_eq!(address(line).as_deref(), Some("http://localhost:5173/"));
        assert_eq!(address("see https://example.com:443"), None);
    }
}
