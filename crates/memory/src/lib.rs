//! Project memory: an incremental index of symbols and calls, so an agent can
//! ask about code instead of reading all of it.
//!
//! Source files are the truth. The database is a cache that can be deleted.
//!
//! Calls are matched to definitions **by name**. That is fast and works for
//! every language, but it is not type-aware, so results say when a name has
//! more than one definition.

mod lang;
mod links;
mod parse;
mod problems;
mod project;
pub mod render;
mod syntax;

use ignore::WalkBuilder;
use rusqlite::{Connection, params};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub use lang::Lang;
pub use links::Dependencies;
pub use problems::Problem;
pub use syntax::{SyntaxError, syntax_errors};

const SCHEMA_VERSION: i32 = 6;
const MAX_FILE_BYTES: u64 = 1024 * 1024;
const STATE_DIR: &str = ".tlstudio";

#[derive(Debug)]
pub enum Error {
    Db(rusqlite::Error),
    Io(std::io::Error),
    UnsafeStateDir(PathBuf),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Db(e) => write!(f, "index database: {e}"),
            Self::Io(e) => write!(f, "file system: {e}"),
            Self::UnsafeStateDir(p) => {
                write!(f, "{} must be a real directory, not a link", p.display())
            }
        }
    }
}
impl std::error::Error for Error {}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Db(e)
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Default, Serialize)]
pub struct IndexReport {
    pub files: usize,
    pub updated: usize,
    pub removed: usize,
    pub skipped: usize,
}

#[derive(Debug, Serialize)]
pub struct Symbol {
    pub name: String,
    pub kind: String,
    pub path: String,
    pub line: usize,
    pub end_line: usize,
    pub signature: String,
}

#[derive(Debug, Serialize)]
pub struct Caller {
    /// `None` for a call at file top level.
    pub caller: Option<String>,
    pub callee: String,
    pub path: String,
    pub line: usize,
    pub text: String,
    /// Distance from the symbol asked about; 1 is a direct caller.
    pub depth: usize,
}

#[derive(Debug, Serialize)]
pub struct Callers {
    /// The symbols that share the asked name. Above 1, matches are uncertain.
    pub definitions: Vec<Symbol>,
    pub calls: Vec<Caller>,
    pub truncated: bool,
    /// Files that mention the name but were not fully parsed.
    pub unsure: Vec<String>,
}

/// Places where parts of the project disagree. Reads the files as they are.
pub fn problems(root: &Path) -> Vec<Problem> {
    problems::find(&project::Project::read(root))
}

/// What the file at `path` (relative, with `/`) imports, and who imports it.
pub fn dependencies(root: &Path, path: &str) -> Dependencies {
    links::dependencies(&project::Project::read(root), path)
}

/// Lines where `name` is used other than by calling or declaring it.
pub fn mentions(root: &Path, name: &str, limit: usize) -> Vec<(String, usize, String)> {
    links::mentions(&project::Project::read(root), name, limit)
}

pub struct Index {
    root: PathBuf,
    db: Connection,
}

impl Index {
    pub fn open(root: &Path) -> Result<Self> {
        let root = root.canonicalize()?;
        let state = root.join(STATE_DIR);
        match fs::symlink_metadata(&state) {
            Ok(m) if !m.is_dir() => return Err(Error::UnsafeStateDir(state)),
            Ok(_) => {}
            Err(_) => fs::create_dir(&state)?,
        }
        // Keep the cache out of the user's repository.
        let ignore_file = state.join(".gitignore");
        if fs::symlink_metadata(&ignore_file).is_err() {
            fs::write(&ignore_file, "*\n")?;
        }

        let db = Connection::open(state.join("index.db"))?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.pragma_update(None, "foreign_keys", true)?;
        let version: i32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version != SCHEMA_VERSION {
            db.execute_batch(
                "DROP TABLE IF EXISTS calls;
                 DROP TABLE IF EXISTS symbols;
                 DROP TABLE IF EXISTS files;",
            )?;
        }
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS files(
                 id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE,
                 mtime INTEGER NOT NULL, size INTEGER NOT NULL, hash BLOB NOT NULL,
                 partial INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE IF NOT EXISTS symbols(
                 id INTEGER PRIMARY KEY,
                 file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
                 name TEXT NOT NULL, kind TEXT NOT NULL,
                 line INTEGER NOT NULL, end_line INTEGER NOT NULL, signature TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS calls(
                 file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
                 name TEXT NOT NULL, line INTEGER NOT NULL, text TEXT NOT NULL,
                 caller_id INTEGER REFERENCES symbols(id) ON DELETE CASCADE);
             CREATE INDEX IF NOT EXISTS symbols_name ON symbols(name);
             CREATE INDEX IF NOT EXISTS symbols_file ON symbols(file_id);
             CREATE INDEX IF NOT EXISTS calls_name ON calls(name);
             CREATE INDEX IF NOT EXISTS calls_file ON calls(file_id);
             CREATE INDEX IF NOT EXISTS calls_caller ON calls(caller_id);",
        )?;
        db.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(Self { root, db })
    }

    /// Brings the index up to date. Unchanged files cost one `stat` each.
    pub fn refresh(&mut self) -> Result<IndexReport> {
        let tx = self.db.transaction()?;
        let mut known: HashMap<String, (i64, i64, i64, Vec<u8>)> = HashMap::new();
        {
            let mut q = tx.prepare("SELECT path, id, mtime, size, hash FROM files")?;
            let rows = q.query_map([], |r| {
                Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            })?;
            for row in rows {
                let (path, info) = row?;
                known.insert(path, info);
            }
        }

        let mut report = IndexReport::default();
        // Symlinks are not followed, so nothing outside the project is read.
        let walker = WalkBuilder::new(&self.root)
            .require_git(false)
            .filter_entry(|e| {
                !matches!(
                    e.file_name().to_str(),
                    Some("node_modules" | "target" | "vendor" | STATE_DIR)
                )
            })
            .build();
        for entry in walker.flatten() {
            if !entry.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            let path = entry.path();
            let Some(lang) = path
                .extension()
                .and_then(|e| e.to_str())
                .and_then(Lang::from_extension)
            else {
                continue;
            };
            let Ok(rel) = path.strip_prefix(&self.root) else {
                continue;
            };
            let rel = rel.to_string_lossy().replace('\\', "/");
            let Ok(meta) = entry.metadata() else {
                report.skipped += 1;
                continue;
            };
            if meta.len() > MAX_FILE_BYTES {
                report.skipped += 1;
                continue;
            }
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos() as i64);
            let size = meta.len() as i64;
            let old = known.remove(&rel);
            if old.as_ref().is_some_and(|o| o.1 == mtime && o.2 == size) {
                report.files += 1;
                continue;
            }
            let Ok(source) = fs::read_to_string(path) else {
                // Unreadable or not UTF-8: drop whatever was indexed before.
                if let Some(o) = old {
                    tx.execute("DELETE FROM files WHERE id=?1", [o.0])?;
                }
                report.skipped += 1;
                continue;
            };
            report.files += 1;
            let hash = blake3::hash(source.as_bytes());
            if let Some(o) = &old {
                if o.3 == hash.as_bytes() {
                    tx.execute("UPDATE files SET mtime=?1 WHERE id=?2", [mtime, o.0])?;
                    continue;
                }
                tx.execute("DELETE FROM files WHERE id=?1", [o.0])?;
            }
            store(&tx, &rel, mtime, size, hash.as_bytes(), lang, &source)?;
            report.updated += 1;
        }
        for (id, ..) in known.into_values() {
            tx.execute("DELETE FROM files WHERE id=?1", [id])?;
            report.removed += 1;
        }
        tx.commit()?;
        Ok(report)
    }

    /// Exact name matches first, then names containing the query.
    pub fn find(&self, query: &str, limit: usize) -> Result<Vec<Symbol>> {
        self.symbols(
            "WHERE instr(lower(s.name), lower(?1)) > 0
             ORDER BY s.name <> ?1, length(s.name), f.path, s.line LIMIT ?2",
            params![query, limit as i64],
        )
    }

    /// Every symbol of one file, in source order.
    pub fn outline(&self, path: &str) -> Result<Vec<Symbol>> {
        let path = path.trim_start_matches("./").replace('\\', "/");
        self.symbols("WHERE f.path = ?1 ORDER BY s.line", params![path])
    }

    fn symbols(&self, tail: &str, args: impl rusqlite::Params) -> Result<Vec<Symbol>> {
        let sql = format!(
            "SELECT s.name, s.kind, f.path, s.line, s.end_line, s.signature
             FROM symbols s JOIN files f ON f.id = s.file_id {tail}"
        );
        let mut q = self.db.prepare(&sql)?;
        let rows = q.query_map(args, |r| {
            Ok(Symbol {
                name: r.get(0)?,
                kind: r.get(1)?,
                path: r.get(2)?,
                line: r.get::<_, i64>(3)? as usize,
                end_line: r.get::<_, i64>(4)? as usize,
                signature: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Read when asked, so only the few partly parsed files cost anything.
    fn partial_mentions(&self, name: &str) -> Result<Vec<String>> {
        let mut q = self
            .db
            .prepare("SELECT path FROM files WHERE partial ORDER BY path")?;
        let paths = q.query_map([], |r| r.get::<_, String>(0))?;
        let mut found = Vec::new();
        for path in paths {
            let path = path?;
            if fs::read_to_string(self.root.join(&path)).is_ok_and(|s| s.contains(name)) {
                found.push(path);
            }
        }
        Ok(found)
    }

    /// Who calls `name`, and who calls them, up to `depth` levels: what may be
    /// affected by changing it.
    pub fn callers(&self, name: &str, depth: usize, limit: usize) -> Result<Callers> {
        let definitions = self.symbols("WHERE s.name = ?1 ORDER BY f.path, s.line", [name])?;
        let mut q = self.db.prepare(
            "SELECT s.name, f.path, c.line, c.text FROM calls c
             JOIN files f ON f.id = c.file_id
             LEFT JOIN symbols s ON s.id = c.caller_id
             WHERE c.name = ?1 ORDER BY f.path, c.line",
        )?;
        let mut out = Callers {
            definitions,
            calls: Vec::new(),
            truncated: false,
            unsure: self.partial_mentions(name)?,
        };
        let mut seen = HashSet::from([name.to_string()]);
        let mut frontier = vec![name.to_string()];
        for level in 1..=depth.max(1) {
            let mut next = Vec::new();
            for callee in &frontier {
                let mut rows = q.query([callee])?;
                while let Some(row) = rows.next()? {
                    if out.calls.len() >= limit {
                        out.truncated = true;
                        return Ok(out);
                    }
                    let caller: Option<String> = row.get(0)?;
                    if let Some(c) = &caller
                        && seen.insert(c.clone())
                    {
                        next.push(c.clone());
                    }
                    out.calls.push(Caller {
                        caller,
                        callee: callee.clone(),
                        path: row.get(1)?,
                        line: row.get::<_, i64>(2)? as usize,
                        text: row.get(3)?,
                        depth: level,
                    });
                }
            }
            frontier = next;
        }
        Ok(out)
    }
}

fn store(
    tx: &Connection,
    path: &str,
    mtime: i64,
    size: i64,
    hash: &[u8],
    lang: Lang,
    source: &str,
) -> Result<()> {
    let parsed = parse::parse(lang, source);
    tx.prepare_cached(
        "INSERT INTO files(path, mtime, size, hash, partial) VALUES(?1,?2,?3,?4,?5)",
    )?
    .execute(params![path, mtime, size, hash, parsed.partial])?;
    let file_id = tx.last_insert_rowid();
    let mut ids = Vec::with_capacity(parsed.symbols.len());
    let mut add_symbol = tx.prepare_cached(
        "INSERT INTO symbols(file_id, name, kind, line, end_line, signature)
         VALUES(?1,?2,?3,?4,?5,?6)",
    )?;
    for s in &parsed.symbols {
        add_symbol.execute(params![
            file_id,
            s.name,
            s.kind,
            s.line as i64,
            s.end_line as i64,
            s.signature
        ])?;
        ids.push(tx.last_insert_rowid());
    }
    let mut add_call = tx.prepare_cached(
        "INSERT INTO calls(file_id, name, line, text, caller_id) VALUES(?1,?2,?3,?4,?5)",
    )?;
    for c in &parsed.calls {
        add_call.execute(params![
            file_id,
            c.name,
            c.line as i64,
            c.text,
            c.caller.map(|i| ids[i])
        ])?;
    }
    Ok(())
}
