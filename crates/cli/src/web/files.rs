//! The project's files as the person's own editor sees them. Unlike the agent
//! and the preview, the person may open their secrets: it is their folder.
//! Nothing outside the project is reached, by `..` or through a link.

use base64::Engine;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

const MAX_LISTED: usize = 5000;
const MAX_FILE: u64 = 2 * 1024 * 1024;
/// Listed, but not looked into: thousands of files nobody writes by hand.
const CLOSED: &[&str] = &[
    "node_modules",
    "target",
    "vendor",
    "__pycache__",
    ".venv",
    "venv",
];

/// Where `relative` is inside `root`, whether or not it exists yet.
pub fn inside(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let refused = || format!("{relative}: not a file of this project");
    let mut full = root.to_path_buf();
    for part in Path::new(relative).components() {
        let Component::Normal(name) = part else {
            return Err(refused());
        };
        let text = name.to_str().ok_or_else(refused)?;
        // Windows opens `.git.` and `a::$DATA` as the plain names.
        if text
            .trim_end_matches(['.', ' '])
            .eq_ignore_ascii_case(".git")
            || (cfg!(windows) && (text.contains(':') || text.ends_with(['.', ' ', '~'])))
            || (cfg!(windows) && text.to_ascii_lowercase().starts_with("git~"))
        {
            return Err(refused());
        }
        full.push(name);
        if fs::symlink_metadata(&full).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(refused());
        }
    }
    if full == root {
        return Err(refused());
    }
    Ok(full)
}

/// Every file and folder, folders first at each level.
pub fn list(root: &Path) -> Value {
    let mut out = Vec::new();
    let mut truncated = false;
    let mut pending = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = pending.pop() {
        let mut entries: Vec<(bool, String, PathBuf)> = fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let kind = e.file_type().ok()?;
                (!kind.is_symlink() && name != ".git" && name != ".tlstudio")
                    .then(|| (kind.is_dir(), name, e.path()))
            })
            .collect();
        entries.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
        });
        for (is_dir, name, path) in entries {
            if out.len() >= MAX_LISTED {
                truncated = true;
                break;
            }
            let relative = format!("{prefix}{name}");
            let closed = is_dir && CLOSED.contains(&name.as_str());
            out.push(json!({"path": relative, "dir": is_dir, "closed": closed}));
            if is_dir && !closed {
                pending.push((path, format!("{relative}/")));
            }
        }
    }
    json!({"files": out, "truncated": truncated})
}

/// A short mark of a file's content, to notice that someone else changed it.
fn mark(content: &[u8]) -> String {
    use std::hash::{DefaultHasher, Hasher};
    let mut hasher = DefaultHasher::new();
    hasher.write(content);
    format!("{:016x}", hasher.finish())
}

pub fn read(root: &Path, relative: &str) -> Result<Value, String> {
    let path = inside(root, relative)?;
    let fail = |e: std::io::Error| format!("{relative}: {e}");
    let size = fs::metadata(&path).map_err(fail)?.len();
    if size > MAX_FILE {
        return Err(format!("{relative}: too large to edit here"));
    }
    let bytes = fs::read(&path).map_err(fail)?;
    let mark = mark(&bytes);
    let content = String::from_utf8(bytes)
        .map_err(|_| format!("{relative}: not a text file, so it cannot be edited here"))?;
    Ok(json!({"content": content, "mark": mark}))
}

/// Saves `content`, unless the file changed since `expected` was read.
pub fn write(
    root: &Path,
    relative: &str,
    content: &str,
    expected: Option<&str>,
) -> Result<Value, String> {
    let path = inside(root, relative)?;
    let fail = |e: std::io::Error| format!("{relative}: {e}");
    let now = fs::read(&path).ok();
    if let (Some(expected), Some(now)) = (expected, &now)
        && mark(now) != expected
    {
        return Ok(json!({"conflict": true}));
    }
    // Written beside and renamed, so a crash leaves no half file.
    let partial = path.with_file_name(format!(".tl-save-{}", std::process::id()));
    let mut file = fs::File::create(&partial).map_err(fail)?;
    let done = file
        .write_all(content.as_bytes())
        .and_then(|()| {
            if let Ok(old) = fs::metadata(&path) {
                file.set_permissions(old.permissions())?;
            }
            drop(file);
            fs::rename(&partial, &path)
        })
        .map_err(fail);
    if done.is_err() {
        let _ = fs::remove_file(&partial);
    }
    done?;
    Ok(json!({"mark": mark(content.as_bytes())}))
}

pub fn create(root: &Path, relative: &str, folder: bool) -> Result<(), String> {
    let path = inside(root, relative)?;
    let fail = |e: std::io::Error| format!("{relative}: {e}");
    if path.exists() {
        return Err(format!("{relative}: already there"));
    }
    if folder {
        return fs::create_dir_all(&path).map_err(fail);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(fail)?;
    }
    fs::File::create_new(&path).map(drop).map_err(fail)
}

pub fn rename(root: &Path, from: &str, to: &str) -> Result<(), String> {
    let (old, new) = (inside(root, from)?, inside(root, to)?);
    if new.exists() {
        return Err(format!("{to}: already there"));
    }
    if let Some(parent) = new.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{to}: {e}"))?;
    }
    fs::rename(old, new).map_err(|e| format!("{from}: {e}"))
}

const MAX_ATTACHED: usize = 3_000_000;

/// A file the person hands over, put in `attachments/` of the project under a
/// plain name that replaces nothing. Returns where.
pub fn attach(root: &Path, name: &str, data: &str) -> Result<String, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| "that file did not arrive whole")?;
    if bytes.len() > MAX_ATTACHED {
        return Err("the file is larger than 3 MB".into());
    }
    let name: String = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '-'
            }
        })
        .take(80)
        .collect();
    let name = name.trim_start_matches(['.', '-']);
    let name = if name.is_empty() { "file" } else { name };
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) => (stem, format!(".{ext}")),
        None => (name, String::new()),
    };
    // Checked for a link that leads out before the folder is made.
    let folder = inside(root, "attachments")?;
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    for number in 1..100 {
        let file = match number {
            1 => format!("{stem}{ext}"),
            _ => format!("{stem}-{number}{ext}"),
        };
        let relative = format!("attachments/{file}");
        let path = inside(root, &relative)?;
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut out) => {
                std::io::Write::write_all(&mut out, &bytes).map_err(|e| e.to_string())?;
                return Ok(relative);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("too many files with that name".into())
}

pub fn delete(root: &Path, relative: &str) -> Result<(), String> {
    let path = inside(root, relative)?;
    let done = if path.is_dir() {
        fs::remove_dir_all(&path)
    } else {
        fs::remove_file(&path)
    };
    done.map_err(|e| format!("{relative}: {e}"))
}

/// The folders of `path`, for choosing a project when the system gives us no
/// window of its own for it. An empty path is the person's home.
pub fn folders(path: &str) -> Result<Value, String> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let path = match path {
        "" => PathBuf::from(home.ok_or("no home folder")?),
        given => PathBuf::from(given),
    };
    if !path.is_absolute() {
        return Err("not a full path".into());
    }
    let mut names: Vec<String> = fs::read_dir(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with(['.', '$']))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.truncate(1000);
    let drives: Vec<String> = if cfg!(windows) {
        (b'A'..=b'Z')
            .map(|c| format!("{}:\\", c as char))
            .filter(|d| Path::new(d).is_dir())
            .collect()
    } else {
        Vec::new()
    };
    let dirs: Vec<Value> = names
        .iter()
        .map(|n| json!({"name": n, "path": path.join(n)}))
        .collect();
    Ok(json!({"path": path, "parent": path.parent(), "dirs": dirs, "drives": drives}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_editor_stays_in_the_project_and_notices_other_changes() {
        let root = std::env::temp_dir().join(format!("tl-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(".git")).unwrap();
        for bad in [
            "",
            "..",
            "../x",
            "/etc/passwd",
            "a/../../x",
            ".git/config",
            ".GIT/x",
        ] {
            assert!(inside(&root, bad).is_err(), "{bad}");
        }
        create(&root, "src/a.js", false).unwrap();
        let first = read(&root, "src/a.js").unwrap();
        let first = first["mark"].as_str().unwrap();
        fs::write(root.join("src/a.js"), "someone else").unwrap();
        let refused = write(&root, "src/a.js", "mine", Some(first)).unwrap();
        assert_eq!(refused["conflict"], true);
        write(&root, "src/a.js", "mine", None).unwrap();
        rename(&root, "src/a.js", "b.js").unwrap();
        let names: Vec<String> = list(&root)["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["path"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(names, ["src", "b.js"]);
        delete(&root, "src").unwrap();
        delete(&root, "b.js").unwrap();
        fs::remove_dir_all(&root).unwrap();
    }
}

#[cfg(test)]
mod attach_tests {
    use super::*;

    #[test]
    fn an_attached_file_keeps_a_plain_name_and_replaces_nothing() {
        let dir = std::env::temp_dir().join(format!("tl-attach-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let dir = fs::canonicalize(&dir).unwrap();
        // "hi"
        assert_eq!(
            attach(&dir, "../../a b.txt", "aGk=").unwrap(),
            "attachments/a-b.txt"
        );
        assert_eq!(
            attach(&dir, "a b.txt", "aGk=").unwrap(),
            "attachments/a-b-2.txt"
        );
        assert_eq!(attach(&dir, ".env", "aGk=").unwrap(), "attachments/env");
        assert!(attach(&dir, "x", "not base64!").is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
