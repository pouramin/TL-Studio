//! Looking for text in every file of the project, and replacing it.

use super::files;
use regex::{NoExpand, Regex, RegexBuilder};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

const MAX_FOUND: usize = 1000;
const MAX_FILE: u64 = 1024 * 1024;
/// Shown of a long line, around the match.
const AROUND: usize = 60;

#[derive(Clone, Copy, Default)]
pub struct How {
    pub regex: bool,
    pub case: bool,
    pub word: bool,
}

fn pattern(query: &str, how: How) -> Result<Regex, String> {
    if query.is_empty() {
        return Err("nothing to look for".into());
    }
    let mut source = if how.regex {
        query.to_string()
    } else {
        regex::escape(query)
    };
    if how.word {
        source = format!(r"\b(?:{source})\b");
    }
    RegexBuilder::new(&source)
        .case_insensitive(!how.case)
        .size_limit(1 << 20)
        .build()
        .map_err(|e| format!("not a pattern: {e}"))
}

/// The text files worth looking into, by their paths in the project.
pub fn text_files(root: &Path) -> impl Iterator<Item = (String, String)> {
    let listed = files::list(root);
    let paths: Vec<String> = listed["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["dir"] == false)
        .filter_map(|f| f["path"].as_str().map(str::to_string))
        .collect();
    let root = root.to_path_buf();
    paths.into_iter().filter_map(move |path| {
        let full = files::inside(&root, &path).ok()?;
        if fs::metadata(&full).ok()?.len() > MAX_FILE {
            return None;
        }
        let content = String::from_utf8(fs::read(full).ok()?).ok()?;
        (!content.contains('\0')).then_some((path, content))
    })
}

/// A column as an editor counts it: UTF-16 units, from 1.
fn column(text: &str) -> usize {
    text.encode_utf16().count() + 1
}

pub fn search(root: &Path, query: &str, how: How) -> Result<Value, String> {
    let pattern = pattern(query, how)?;
    let mut found = Vec::new();
    let mut truncated = false;
    'files: for (path, content) in text_files(root) {
        for (number, line) in content.lines().enumerate() {
            for hit in pattern.find_iter(line) {
                if hit.is_empty() {
                    continue;
                }
                if found.len() >= MAX_FOUND {
                    truncated = true;
                    break 'files;
                }
                let before = &line[..hit.start()];
                let start = before
                    .char_indices()
                    .rev()
                    .nth(AROUND - 1)
                    .map_or(0, |(i, _)| i);
                let after: String = line[hit.end()..].chars().take(AROUND).collect();
                let matched: String = hit.as_str().chars().take(AROUND * 2).collect();
                found.push(json!({
                    "path": path, "line": number + 1, "column": column(before),
                    "before": line[start..hit.start()], "match": matched, "after": after,
                }));
            }
        }
    }
    Ok(json!({"found": found, "truncated": truncated}))
}

/// Replaces every match in the named files and returns how many there were.
pub fn replace(
    root: &Path,
    query: &str,
    how: How,
    with: &str,
    paths: &[String],
) -> Result<usize, String> {
    let pattern = pattern(query, how)?;
    let mut total = 0;
    for path in paths {
        let full = files::inside(root, path)?;
        let content = fs::read_to_string(&full).map_err(|e| format!("{path}: {e}"))?;
        // Line by line, as the search looked, keeping each line's ending.
        let mut out = String::with_capacity(content.len());
        let mut count = 0;
        for piece in content.split_inclusive('\n') {
            let line = piece.trim_end_matches(['\n', '\r']);
            count += pattern.find_iter(line).filter(|m| !m.is_empty()).count();
            let done = if how.regex {
                // `$1` stands for what the pattern caught.
                pattern.replace_all(line, with)
            } else {
                pattern.replace_all(line, NoExpand(with))
            };
            out.push_str(&done);
            out.push_str(&piece[line.len()..]);
        }
        if out != content {
            files::write(root, path, &out, None)?;
            total += count;
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_found_where_it_is_and_replaced_keeping_line_ends() {
        let root = std::env::temp_dir().join(format!("tl-search-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.js"), "let سال = Total;\r\ntotal + $1\r\n").unwrap();
        let found = search(&root, "total", How::default()).unwrap();
        assert_eq!(found["found"].as_array().unwrap().len(), 2);
        assert_eq!(found["found"][0]["column"], 11);
        let exact = How {
            case: true,
            ..How::default()
        };
        let count = replace(&root, "total", exact, "$1sum", &["a.js".into()]).unwrap();
        assert_eq!(count, 1);
        let text = fs::read_to_string(root.join("a.js")).unwrap();
        assert_eq!(text, "let سال = Total;\r\n$1sum + $1\r\n");
        assert!(
            search(
                &root,
                "(",
                How {
                    regex: true,
                    ..exact
                }
            )
            .is_err()
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
