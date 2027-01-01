//! Terminals for the person: their own shell, in the project folder, with
//! their own rights. The agent cannot reach them: it has no token.

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const MAX_OPEN: usize = 6;
/// Kept for a page that reads late; older output is dropped.
const KEPT: usize = 256 * 1024;
const POLL: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Output {
    bytes: Vec<u8>,
    /// How many bytes were dropped from the front.
    dropped: u64,
    ended: bool,
}

struct Terminal {
    output: Arc<(Mutex<Output>, Condvar)>,
    input: Mutex<Box<dyn Write + Send>>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let mut child = self.child.lock().expect("not poisoned");
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[derive(Default)]
pub struct Terminals {
    open: Mutex<HashMap<u64, Arc<Terminal>>>,
    last: Mutex<u64>,
}

fn shell() -> CommandBuilder {
    if cfg!(windows) {
        let mut command = CommandBuilder::new("powershell.exe");
        command.arg("-NoLogo");
        command
    } else {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
        let mut command = CommandBuilder::new(shell);
        command.env("TERM", "xterm-256color");
        command
    }
}

fn size(cols: u64, rows: u64) -> PtySize {
    PtySize {
        cols: cols.clamp(2, 500) as u16,
        rows: rows.clamp(2, 300) as u16,
        pixel_width: 0,
        pixel_height: 0,
    }
}

impl Terminals {
    fn get(&self, id: u64) -> Result<Arc<Terminal>, String> {
        let open = self.open.lock().expect("not poisoned");
        open.get(&id)
            .cloned()
            .ok_or_else(|| "no such terminal".into())
    }

    pub fn start(&self, root: &Path, cols: u64, rows: u64) -> Result<u64, String> {
        let mut open = self.open.lock().expect("not poisoned");
        if open.len() >= MAX_OPEN {
            return Err("too many terminals are open".into());
        }
        let fail = |e: &dyn std::fmt::Display| format!("terminal: {e}");
        let pair = native_pty_system()
            .openpty(size(cols, rows))
            .map_err(|e| fail(&e))?;
        let mut command = shell();
        command.cwd(tl_agent::tools::plain(root));
        let child = pair.slave.spawn_command(command).map_err(|e| fail(&e))?;
        let mut reader = pair.master.try_clone_reader().map_err(|e| fail(&e))?;
        let input = pair.master.take_writer().map_err(|e| fail(&e))?;
        let output: Arc<(Mutex<Output>, Condvar)> = Arc::default();
        let writing = output.clone();
        std::thread::spawn(move || {
            let mut buffer = [0u8; 8192];
            loop {
                let read = reader.read(&mut buffer).unwrap_or(0);
                let mut output = writing.0.lock().expect("not poisoned");
                if read == 0 {
                    output.ended = true;
                    writing.1.notify_all();
                    return;
                }
                output.bytes.extend_from_slice(&buffer[..read]);
                let extra = output.bytes.len().saturating_sub(KEPT);
                output.bytes.drain(..extra);
                output.dropped += extra as u64;
                writing.1.notify_all();
            }
        });
        let mut last = self.last.lock().expect("not poisoned");
        *last += 1;
        open.insert(
            *last,
            Arc::new(Terminal {
                output,
                input: Mutex::new(input),
                master: Mutex::new(pair.master),
                child: Mutex::new(child),
            }),
        );
        Ok(*last)
    }

    /// What came after byte `after`, waiting a while if nothing did. Only whole
    /// characters are handed out.
    pub fn read(&self, id: u64, after: u64) -> Result<Value, String> {
        let terminal = self.get(id)?;
        let (lock, changed) = &*terminal.output;
        let mut output = lock.lock().expect("not poisoned");
        let started = Instant::now();
        loop {
            let from = after.saturating_sub(output.dropped) as usize;
            let new = output.bytes.get(from..).unwrap_or_default();
            let whole = match std::str::from_utf8(new) {
                Err(cut) if cut.error_len().is_none() => cut.valid_up_to(),
                _ => new.len(),
            };
            // A shell that ended can no longer finish a character.
            let ended = output.ended && whole == 0;
            // The child of a Windows terminal can end with the pipe still open.
            let gone = || {
                let mut child = terminal.child.lock().expect("not poisoned");
                matches!(child.try_wait(), Ok(Some(_)))
            };
            if whole > 0 || ended || started.elapsed() >= POLL || (new.is_empty() && gone()) {
                let next = output.dropped + (from.min(output.bytes.len()) + whole) as u64;
                return Ok(json!({
                    "data": String::from_utf8_lossy(&new[..whole]),
                    "next": next,
                    "ended": ended || (whole == 0 && gone()),
                }));
            }
            output = changed
                .wait_timeout(output, Duration::from_millis(500))
                .expect("not poisoned")
                .0;
        }
    }

    pub fn write(&self, id: u64, data: &str) -> Result<(), String> {
        let terminal = self.get(id)?;
        let mut input = terminal.input.lock().expect("not poisoned");
        input
            .write_all(data.as_bytes())
            .and_then(|()| input.flush())
            .map_err(|e| format!("terminal: {e}"))
    }

    pub fn resize(&self, id: u64, cols: u64, rows: u64) -> Result<(), String> {
        let terminal = self.get(id)?;
        let master = terminal.master.lock().expect("not poisoned");
        master
            .resize(size(cols, rows))
            .map_err(|e| format!("terminal: {e}"))
    }

    pub fn close(&self, id: u64) {
        let old = self.open.lock().expect("not poisoned").remove(&id);
        drop(old);
    }

    pub fn close_all(&self) {
        let old = std::mem::take(&mut *self.open.lock().expect("not poisoned"));
        drop(old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_runs_in_the_project_and_answers() {
        let terminals = Terminals::default();
        let id = terminals.start(&std::env::temp_dir(), 80, 24).unwrap();
        // Enter is a carriage return, as a keyboard sends it. A Windows
        // terminal first asks where the cursor is, which the page's answers.
        if cfg!(windows) {
            terminals.write(id, "\x1b[1;1R").unwrap();
            terminals.write(id, "echo \"tl-$(40+2)\"\rexit\r").unwrap();
        } else {
            terminals.write(id, "echo tl-$((40+2)); exit\r").unwrap();
        }
        let (mut all, mut after) = (String::new(), 0);
        for _ in 0..200 {
            let news = terminals.read(id, after).unwrap();
            all.push_str(news["data"].as_str().unwrap());
            after = news["next"].as_u64().unwrap();
            if news["ended"] == true {
                break;
            }
        }
        assert!(all.contains("tl-42"), "{all}");
        terminals.close(id);
        assert!(terminals.read(id, 0).is_err());
    }
}
