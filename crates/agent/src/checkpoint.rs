//! A copy of the project taken before each task, so the task can be undone.
//! It is kept outside the project, where commands run by the agent cannot
//! reach it, and stores each distinct file once.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Never copied and never touched by a restore: version control, this tool's
/// own state, and folders a build or an install creates again.
const LEFT_ALONE: &[&str] = &[
    ".git",
    ".tlstudio",
    "node_modules",
    "target",
    "vendor",
    ".venv",
    "venv",
    "__pycache__",
    ".next",
];
const MAX_FILE_BYTES: u64 = 20_000_000;
const KEPT: usize = 30;

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
enum Entry {
    File { hash: String, mode: u32 },
    Link(PathBuf),
    Folder,
}

/// What the project held at one moment.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct State {
    entries: BTreeMap<String, Entry>,
    /// Too large to copy. A restore leaves them as they are.
    pub too_large: BTreeSet<String>,
}

#[derive(Debug, Default)]
pub struct Restored {
    pub written: usize,
    pub removed: usize,
    pub too_large: Vec<String>,
}

/// One file that differs from a checkpoint. A side is `None` when the file is
/// not there, and empty when it is not text.
#[derive(Debug)]
pub struct Change {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// A short name for a project, from where it is.
pub fn project_key(root: &Path) -> String {
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let name = blake3::hash(root.to_string_lossy().as_bytes()).to_hex();
    name.as_str()[..16].to_string()
}

pub struct Checkpoints {
    root: PathBuf,
    store: PathBuf,
}

fn fail<T>(path: &Path, result: std::io::Result<T>) -> Result<T, String> {
    result.map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(unix)]
fn mode_of(meta: &fs::Metadata) -> u32 {
    std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o777
}

#[cfg(not(unix))]
fn mode_of(_: &fs::Metadata) -> u32 {
    0
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_: &Path, _: u32) -> std::io::Result<()> {
    Ok(())
}

impl Checkpoints {
    /// `data` is this program's own folder; each project gets its own part.
    pub fn new(root: &Path, data: &Path) -> Result<Self, String> {
        let root = fail(root, fs::canonicalize(root))?;
        let store = real(data).join("checkpoints").join(project_key(&root));
        if store.starts_with(&root) {
            return Err("this folder holds TL Studio's own data; open a project folder".into());
        }
        Ok(Self { root, store })
    }

    /// Walks the project. With `keep`, file contents are stored as well.
    fn scan(&self, keep: bool) -> Result<State, String> {
        let objects = self.store.join("objects");
        if keep {
            fail(&objects, fs::create_dir_all(&objects))?;
        }
        let mut state = State::default();
        let mut folders = vec![self.root.clone()];
        while let Some(folder) = folders.pop() {
            for item in fail(&folder, fs::read_dir(&folder))? {
                let item = fail(&folder, item)?;
                let path = item.path();
                let name = item.file_name();
                if LEFT_ALONE.iter().any(|left| name == *left) {
                    continue;
                }
                let relative = path.strip_prefix(&self.root).unwrap_or(&path);
                let Some(relative) = relative.to_str() else {
                    return Err(format!("{}: the name is not text", path.display()));
                };
                let relative = relative.replace('\\', "/");
                let meta = fail(&path, fs::symlink_metadata(&path))?;
                let entry = if meta.file_type().is_symlink() {
                    Entry::Link(fail(&path, fs::read_link(&path))?)
                } else if meta.is_dir() {
                    folders.push(path.clone());
                    Entry::Folder
                } else if !meta.is_file() {
                    continue;
                } else if meta.len() > MAX_FILE_BYTES {
                    state.too_large.insert(relative);
                    continue;
                } else {
                    let content = fail(&path, fs::read(&path))?;
                    let hash = blake3::hash(&content).to_hex().to_string();
                    let object = objects.join(&hash);
                    if keep && !object.exists() {
                        write_private(&object, &content)?;
                    }
                    Entry::File {
                        hash,
                        mode: mode_of(&meta),
                    }
                };
                state.entries.insert(relative, entry);
            }
        }
        Ok(state)
    }

    /// The project as it is now, without storing anything.
    pub fn state(&self) -> Result<State, String> {
        self.scan(false)
    }

    /// The files that differ from `before`, which `take` returned earlier.
    pub fn changes(&self, before: &State) -> Result<Vec<Change>, String> {
        let now = self.state()?;
        let paths: BTreeSet<&String> = before.entries.keys().chain(now.entries.keys()).collect();
        let text = |path: PathBuf| {
            fs::read(path)
                .ok()
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .unwrap_or_default()
        };
        let mut found = Vec::new();
        for path in paths {
            let (old, new) = (before.entries.get(path), now.entries.get(path));
            let file = |e: Option<&Entry>| match e {
                Some(Entry::File { hash, .. }) => Some(hash.clone()),
                _ => None,
            };
            let (old, new) = (file(old), file(new));
            if old == new {
                continue;
            }
            found.push(Change {
                path: path.clone(),
                before: old.map(|hash| text(self.store.join("objects").join(hash))),
                after: new.map(|_| text(self.root.join(path))),
            });
        }
        Ok(found)
    }

    /// Whether `redo` has something to put back.
    pub fn can_redo(&self) -> bool {
        self.store.join("redo.json").exists()
    }

    /// Stores the project as it is now.
    pub fn take(&self) -> Result<(PathBuf, State), String> {
        let state = self.scan(true)?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        // Zero padded, so names sort by age.
        let path = self.store.join(format!("{nanos:024}.json"));
        self.save(&path, &state)?;
        self.prune()?;
        Ok((path, state))
    }

    fn save(&self, path: &Path, state: &State) -> Result<(), String> {
        let text = serde_json::to_vec(state).map_err(|e| e.to_string())?;
        write_private(path, &text)
    }

    /// Saved checkpoints, oldest first.
    pub fn list(&self) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = fs::read_dir(&self.store)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|x| x == "json")
                    && p.file_stem().is_some_and(|n| n != "redo")
            })
            .collect();
        found.sort();
        found
    }

    fn load(path: &Path) -> Result<State, String> {
        let text = fail(path, fs::read(path))?;
        serde_json::from_slice(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Takes back the latest task: the project returns to the checkpoint
    /// before it, and what is there now is kept for `redo`.
    pub fn undo(&self) -> Result<Restored, String> {
        let last = self.list().pop().ok_or("nothing to undo")?;
        let target = Self::load(&last)?;
        let now = self.scan(true)?;
        self.save(&self.store.join("redo.json"), &now)?;
        let restored = self.restore(&target, &now)?;
        fail(&last, fs::remove_file(&last))?;
        Ok(restored)
    }

    /// Puts back what the latest `undo` removed.
    pub fn redo(&self) -> Result<Restored, String> {
        let redo = self.store.join("redo.json");
        if !redo.exists() {
            return Err("nothing to redo".into());
        }
        let target = Self::load(&redo)?;
        let (_, now) = self.take()?;
        let restored = self.restore(&target, &now)?;
        fail(&redo, fs::remove_file(&redo))?;
        Ok(restored)
    }

    fn restore(&self, target: &State, now: &State) -> Result<Restored, String> {
        let mut done = Restored {
            too_large: target.too_large.union(&now.too_large).cloned().collect(),
            ..Restored::default()
        };
        // Everything read first: a missing object must stop the restore before
        // anything in the project changes.
        for entry in target.entries.values() {
            if let Entry::File { hash, .. } = entry
                && !self.store.join("objects").join(hash).is_file()
            {
                return Err("the checkpoint is damaged; nothing was changed".into());
            }
        }
        // Remove what should not be there, deepest first.
        for (relative, entry) in now.entries.iter().rev() {
            if target.entries.get(relative) == Some(entry) {
                continue;
            }
            let path = self.root.join(relative);
            if *entry == Entry::Folder {
                if target.entries.get(relative) != Some(&Entry::Folder) {
                    // Not empty means it holds something left alone, such as
                    // installed packages: it stays.
                    let _ = fs::remove_dir(&path);
                }
            } else if !target.too_large.contains(relative) {
                fail(&path, fs::remove_file(&path))?;
                done.removed += usize::from(!target.entries.contains_key(relative));
            }
        }
        // Then write what is missing, parents first.
        for (relative, entry) in &target.entries {
            if now.entries.get(relative) == Some(entry) || now.too_large.contains(relative) {
                continue;
            }
            let path = self.root.join(relative);
            match entry {
                Entry::Folder => fail(&path, fs::create_dir_all(&path))?,
                Entry::File { hash, mode } => {
                    let content = self.store.join("objects").join(hash);
                    let content = fail(&content, fs::read(&content))?;
                    fail(&path, fs::write(&path, content))?;
                    fail(&path, set_mode(&path, *mode))?;
                    done.written += 1;
                }
                Entry::Link(to) => {
                    #[cfg(unix)]
                    fail(&path, std::os::unix::fs::symlink(to, &path))?;
                    #[cfg(windows)]
                    fail(&path, std::os::windows::fs::symlink_file(to, &path))?;
                    done.written += 1;
                }
            }
        }
        Ok(done)
    }

    /// Forgets the oldest checkpoints and the files only they used.
    fn prune(&self) -> Result<(), String> {
        let mut all = self.list();
        if all.len() <= KEPT {
            return Ok(());
        }
        for old in all.drain(..all.len() - KEPT) {
            fail(&old, fs::remove_file(&old))?;
        }
        all.push(self.store.join("redo.json"));
        let mut used = BTreeSet::new();
        for path in all.iter().filter(|p| p.exists()) {
            for entry in Self::load(path)?.entries.into_values() {
                if let Entry::File { hash, .. } = entry {
                    used.insert(hash);
                }
            }
        }
        let objects = self.store.join("objects");
        for item in fail(&objects, fs::read_dir(&objects))?.flatten() {
            if !item.file_name().to_str().is_some_and(|n| used.contains(n)) {
                fail(&objects, fs::remove_file(item.path()))?;
            }
        }
        Ok(())
    }

    /// Drops a checkpoint of a task that changed nothing.
    pub fn forget(&self, checkpoint: &Path) {
        // Keeping one too many is harmless.
        let _ = fs::remove_file(checkpoint);
    }
}

/// The path with links resolved as far as it exists, so a link cannot hide
/// that it leads into the project.
fn real(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut head = path;
    loop {
        if let Ok(found) = fs::canonicalize(head) {
            return found.join(rest.iter().rev().collect::<PathBuf>());
        }
        match (head.parent(), head.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name);
                head = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// The copies may hold secrets from the project.
fn write_private(path: &Path, content: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    // Written beside and renamed, so a crash leaves no half copy.
    let partial = path.with_extension("partial");
    let mut file = fail(&partial, options.open(&partial))?;
    fail(&partial, file.write_all(content))?;
    fail(path, fs::rename(&partial, path))
}
