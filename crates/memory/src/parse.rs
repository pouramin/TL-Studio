//! Turns one source file into symbols and call sites.

use crate::lang::Lang;
use tree_sitter::{Node, Parser};

#[derive(Debug)]
pub struct ParsedSymbol {
    pub name: String,
    pub kind: &'static str,
    pub line: usize,
    pub end_line: usize,
    pub signature: String,
}

#[derive(Debug)]
pub struct ParsedCall {
    pub name: String,
    pub line: usize,
    /// The source line of the call, trimmed.
    pub text: String,
    /// Index into `Parsed::symbols` of the innermost enclosing symbol.
    pub caller: Option<usize>,
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub symbols: Vec<ParsedSymbol>,
    pub calls: Vec<ParsedCall>,
}

const MAX_SIGNATURE_CHARS: usize = 160;
const MAX_LINE_CHARS: usize = 120;

pub fn parse(lang: Lang, source: &str) -> Parsed {
    let mut parser = Parser::new();
    let mut out = Parsed::default();
    if parser.set_language(&lang.grammar()).is_err() {
        return out;
    }
    let Some(tree) = parser.parse(source, None) else {
        return out;
    };

    let lines: Vec<&str> = source.lines().collect();

    // Explicit stack: deeply nested files must not overflow the call stack.
    let mut stack: Vec<(Node, Option<usize>)> = vec![(tree.root_node(), None)];
    while let Some((node, mut enclosing)) = stack.pop() {
        if let Some((name, kind)) = declaration(lang, node, source) {
            out.symbols.push(ParsedSymbol {
                name,
                kind,
                line: node.start_position().row + 1,
                end_line: node.end_position().row + 1,
                signature: signature(node, source),
            });
            enclosing = Some(out.symbols.len() - 1);
        }
        if lang.is_call(node.kind())
            && let Some(name) = callee_name(node, source)
        {
            let row = name_row(node);
            out.calls.push(ParsedCall {
                name,
                line: row + 1,
                text: shorten(lines.get(row).map_or("", |l| l.trim()), MAX_LINE_CHARS),
                caller: enclosing,
            });
        }
        for i in (0..node.named_child_count()).rev() {
            if let Some(child) = node.named_child(i as u32) {
                stack.push((child, enclosing));
            }
        }
    }
    out
}

fn declaration(lang: Lang, node: Node, source: &str) -> Option<(String, &'static str)> {
    if let Some(kind) = lang.symbol_kind(node.kind()) {
        let name = node.child_by_field_name("name")?;
        return Some((text(name, source), kind));
    }
    // `const handler = () => {}` declares a function in JavaScript/TypeScript.
    if node.kind() == "variable_declarator" {
        let value = node.child_by_field_name("value")?;
        if matches!(value.kind(), "arrow_function" | "function_expression") {
            let name = node.child_by_field_name("name")?;
            return Some((text(name, source), "function"));
        }
    }
    // A class field holding a function is a method: `request = () => {}`.
    // TypeScript calls the field's name `name`, JavaScript `property`.
    if matches!(node.kind(), "public_field_definition" | "field_definition") {
        let value = node.child_by_field_name("value")?;
        if matches!(value.kind(), "arrow_function" | "function_expression") {
            let name = node
                .child_by_field_name("name")
                .or_else(|| node.child_by_field_name("property"))?;
            return Some((text(name, source), "method"));
        }
    }
    None
}

/// The line holding the called name, which in a chain is not where the call starts.
fn name_row(node: Node) -> usize {
    callee(node).unwrap_or(node).start_position().row
}

/// The last identifier of the called expression: `a.b::c()` calls `c`.
fn callee_name(node: Node, source: &str) -> Option<String> {
    let target = callee(node)?;
    target
        .kind()
        .ends_with("identifier")
        .then(|| text(target, source))
}

fn callee(node: Node) -> Option<Node> {
    let mut target = node
        .child_by_field_name("function")
        .or_else(|| node.child_by_field_name("constructor"))?;
    loop {
        let next = ["name", "property", "field", "attribute", "function"]
            .iter()
            .find_map(|field| target.child_by_field_name(field));
        match next {
            Some(inner) => target = inner,
            None => break,
        }
    }
    Some(target)
}

fn text(node: Node, source: &str) -> String {
    source[node.byte_range()].to_string()
}

/// The declaration up to its body, on one line.
fn signature(node: Node, source: &str) -> String {
    let body = node.child_by_field_name("body").or_else(|| {
        node.child_by_field_name("value")
            .and_then(|v| v.child_by_field_name("body"))
    });
    let end = body.map_or(node.end_byte(), |b| b.start_byte());
    let head = &source[node.start_byte()..end];
    let joined = head.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = joined.trim_end_matches(['{', ':', '=', '>']).trim_end();
    shorten(trimmed, MAX_SIGNATURE_CHARS)
}

fn shorten(line: &str, max_chars: usize) -> String {
    match line.char_indices().nth(max_chars) {
        Some((cut, _)) => format!("{}…", &line[..cut]),
        None => line.to_string(),
    }
}
