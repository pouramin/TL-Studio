//! The project's source files, read once, for questions that span files.

use crate::{Lang, MAX_FILE_BYTES, STATE_DIR};
use ignore::WalkBuilder;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tree_sitter::{Node, Parser, Tree};

/// Besides code, what code refers to.
const OTHER: [&str; 5] = ["html", "htm", "sql", "vue", "svelte"];

pub(crate) struct Project {
    pub root: PathBuf,
    /// Path with `/`, relative to the root, to content.
    pub files: BTreeMap<String, String>,
}

impl Project {
    pub fn read(root: &Path) -> Self {
        let walker = WalkBuilder::new(root)
            .require_git(false)
            .filter_entry(|e| {
                !matches!(
                    e.file_name().to_str(),
                    Some("node_modules" | "target" | "vendor" | STATE_DIR)
                )
            })
            .build();
        let mut files = BTreeMap::new();
        for entry in walker.flatten() {
            let path = entry.path();
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let wanted = entry.file_type().is_some_and(|t| t.is_file())
                && (Lang::from_extension(ext).is_some() || OTHER.contains(&ext))
                && !path.to_string_lossy().contains(".min.")
                && entry.metadata().is_ok_and(|m| m.len() <= MAX_FILE_BYTES);
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            if wanted && let Ok(content) = std::fs::read_to_string(path) {
                files.insert(relative.to_string_lossy().replace('\\', "/"), content);
            }
        }
        Self {
            root: root.to_path_buf(),
            files,
        }
    }

    /// Whether a file or folder is there, in the project or not indexed.
    pub fn exists(&self, path: &str) -> bool {
        self.root.join(path).exists()
    }
}

pub(crate) fn lang_of(path: &str) -> Option<Lang> {
    Lang::from_extension(path.rsplit('.').next()?)
}

pub(crate) fn tree(lang: Lang, source: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(&lang.grammar()).ok()?;
    parser.parse(source, None)
}

/// Every node, parents before children. A list, so depth cannot overflow.
pub(crate) fn nodes(tree: &Tree) -> impl Iterator<Item = Node<'_>> {
    let mut stack = vec![tree.root_node()];
    std::iter::from_fn(move || {
        let node = stack.pop()?;
        for i in (0..node.child_count()).rev() {
            stack.extend(node.child(i));
        }
        Some(node)
    })
}

pub(crate) fn text<'a>(node: Node, source: &'a str) -> &'a str {
    &source[node.byte_range()]
}

/// The content of a string literal, its quotes removed.
pub(crate) fn unquote(literal: &str) -> &str {
    let inner = literal.trim_start_matches(|c: char| c.is_ascii_alphabetic() || c == '#');
    ["\"\"\"", "'''", "\"", "'", "`"]
        .iter()
        .find_map(|q| inner.strip_prefix(q)?.strip_suffix(q))
        .unwrap_or(literal)
}

/// The folder of a file, `""` at the top.
pub(crate) fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// `dir` and a relative path put together; `None` if it leaves the project.
pub(crate) fn join(dir: &str, relative: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    Some(parts.join("/"))
}
