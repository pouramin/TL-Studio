//! Git runs the programs named in a repository's settings and hooks, later and
//! outside any sandbox. A confined command may not leave new ones behind. The
//! sandbox itself cannot close one folder inside an open one, so they are put
//! back afterwards.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const SETTINGS: [&str; 2] = ["config", "config.worktree"];
/// Settings that name a program to run.
const RUNNING: [&str; 8] = [
    "fsmonitor",
    "hookspath",
    "sshcommand",
    "pager",
    "editor",
    "[filter",
    "[alias",
    "[include",
];

#[derive(Default)]
struct State {
    /// Path inside `.git` to content; links are never followed.
    files: BTreeMap<PathBuf, (Vec<u8>, fs::Permissions)>,
}

fn read(git: &Path) -> State {
    let mut state = State::default();
    let mut add = |relative: PathBuf| {
        let path = git.join(&relative);
        if let Ok(meta) = fs::symlink_metadata(&path)
            && meta.is_file()
            && let Ok(content) = fs::read(&path)
        {
            state.files.insert(relative, (content, meta.permissions()));
        }
    };
    SETTINGS.iter().for_each(|name| add(name.into()));
    let hooks = git.join("hooks");
    if fs::symlink_metadata(&hooks).is_ok_and(|m| m.is_dir()) {
        for entry in fs::read_dir(hooks).into_iter().flatten().flatten() {
            add(Path::new("hooks").join(entry.file_name()));
        }
    }
    state
}

pub(crate) struct GitGuard {
    git: PathBuf,
    /// `None` if there was no repository.
    before: Option<State>,
    done: bool,
}

impl GitGuard {
    pub fn take(root: &Path) -> Self {
        let git = root.join(".git");
        let before = git.is_dir().then(|| read(&git));
        Self {
            git,
            before,
            done: false,
        }
    }

    /// Puts back what changed; whether anything had.
    pub fn restore(mut self) -> bool {
        self.put_back()
    }

    fn put_back(&mut self) -> bool {
        if std::mem::replace(&mut self.done, true) || !self.git.is_dir() {
            return false;
        }
        let mut changed = false;
        // A link in place of a folder would lead the writes elsewhere.
        for folder in [self.git.clone(), self.git.join("hooks")] {
            if fs::symlink_metadata(&folder).is_ok_and(|m| m.file_type().is_symlink()) {
                let _ = fs::remove_file(&folder);
                changed = true;
            }
        }
        let now = read(&self.git);
        let Some(before) = &self.before else {
            // A new repository: keep it, without anything that runs.
            for (path, (content, _)) in &now.files {
                let full = self.git.join(path);
                if path.starts_with("hooks") {
                    if !path.to_string_lossy().ends_with(".sample") {
                        changed |= fs::remove_file(full).is_ok();
                    }
                    continue;
                }
                let text = String::from_utf8_lossy(content);
                let safe: Vec<&str> = text
                    .lines()
                    .filter(|l| !RUNNING.iter().any(|r| l.to_lowercase().contains(r)))
                    .collect();
                if safe.len() != text.lines().count() {
                    changed |= fs::write(full, safe.join("\n") + "\n").is_ok();
                }
            }
            return changed;
        };
        let names = SETTINGS.iter().map(PathBuf::from).chain(
            fs::read_dir(self.git.join("hooks"))
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| Path::new("hooks").join(e.file_name())),
        );
        for path in names {
            if !before.files.contains_key(&path) {
                changed |= fs::remove_file(self.git.join(path)).is_ok();
            }
        }
        for (path, (content, mode)) in &before.files {
            if now.files.get(path).is_some_and(|(c, _)| c == content) {
                continue;
            }
            changed = true;
            let full = self.git.join(path);
            let _ = fs::remove_file(&full);
            if let Some(parent) = full.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if fs::write(&full, content).is_ok() {
                let _ = fs::set_permissions(&full, mode.clone());
            }
        }
        changed
    }
}

/// Also when the command is abandoned half way.
impl Drop for GitGuard {
    fn drop(&mut self) {
        self.put_back();
    }
}
