//! Where one file stops making sense to its grammar, for an editor to mark.

use crate::project::lang_of;
use serde::Serialize;
use tree_sitter::{Parser, TreeCursor};

const MAX_ERRORS: usize = 30;

/// Lines and columns count from 1; columns are in characters.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SyntaxError {
    pub line: usize,
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
    pub message: String,
}

/// The syntax errors in `source`, read as the language `path` names. Empty for
/// a language this build has no grammar for.
pub fn syntax_errors(path: &str, source: &str) -> Vec<SyntaxError> {
    let mut parser = Parser::new();
    let Some(lang) = lang_of(path) else {
        return Vec::new();
    };
    if parser.set_language(&lang.grammar()).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(source, None) else {
        return Vec::new();
    };
    let lines: Vec<&str> = source.split('\n').collect();
    // The grammar counts bytes; a person counts characters.
    let column = |row: usize, byte: usize| {
        lines
            .get(row)
            .and_then(|line| line.get(..byte))
            .map_or(byte, |before| before.chars().count())
            + 1
    };
    let mut out = Vec::new();
    let mut cursor: TreeCursor = tree.walk();
    // Walked without recursion: deep files must not overflow the stack.
    'walk: while out.len() < MAX_ERRORS {
        let node = cursor.node();
        let bad = node.is_error() || node.is_missing();
        if bad {
            let (from, to) = (node.start_position(), node.end_position());
            // An error can swallow the rest of a file; one line is enough to point at.
            let (end_row, end_byte) = if to.row == from.row {
                (to.row, to.column)
            } else {
                (from.row, lines.get(from.row).map_or(0, |l| l.len()))
            };
            out.push(SyntaxError {
                line: from.row + 1,
                column: column(from.row, from.column),
                end_line: end_row + 1,
                end_column: column(end_row, end_byte),
                message: if node.is_missing() {
                    format!("`{}` is missing here", node.kind())
                } else {
                    "this does not read as code; look here and just before".into()
                },
            });
        }
        if !bad && node.has_error() && cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                break 'walk;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_are_found_where_they_are_and_good_code_has_none() {
        assert!(syntax_errors("a.js", "const a = 'x';\n").is_empty());
        let found = syntax_errors("a.js", "const a = 1;\nconst b = 'We're';\n");
        assert_eq!(found.first().map(|e| e.line), Some(2));
        assert!(!syntax_errors("a.rs", "fn main() {\n").is_empty());
        assert!(!syntax_errors("a.py", "def f(:\n    pass\n").is_empty());
        assert!(syntax_errors("a.unknown", "((((").is_empty());
    }
}
