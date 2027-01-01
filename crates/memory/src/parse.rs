//! Turns one source file into symbols and call sites.

use crate::lang::Lang;
use tree_sitter::{Node, Parser, Point, Range};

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
    /// The grammar could not read all of the file, so calls may be missing.
    pub partial: bool,
}

const MAX_SIGNATURE_CHARS: usize = 160;
const MAX_LINE_CHARS: usize = 120;

pub fn parse(lang: Lang, source: &str) -> Parsed {
    let mut parser = Parser::new();
    let mut out = Parsed::default();
    if parser.set_language(&lang.grammar()).is_err() {
        return out;
    }
    let lines: Vec<&str> = source.lines().collect();

    // The whole file, then the inside of each Rust macro found on the way,
    // which the grammar leaves as loose tokens. A list, not recursion: deeply
    // nested files must not overflow the call stack.
    let mut pending: Vec<(Option<Range>, Option<usize>)> = vec![(None, None)];
    while let Some((range, outer)) = pending.pop() {
        let ranges = range.as_slice();
        if parser.set_included_ranges(ranges).is_err() {
            continue;
        }
        let Some(tree) = parser.parse(source, None) else {
            continue;
        };
        if range.is_none() {
            out.partial = tree.root_node().has_error();
        }
        walk(
            lang,
            source,
            &lines,
            tree.root_node(),
            outer,
            &mut out,
            &mut pending,
        );
    }
    out
}

fn walk(
    lang: Lang,
    source: &str,
    lines: &[&str],
    root: Node,
    outer: Option<usize>,
    out: &mut Parsed,
    pending: &mut Vec<(Option<Range>, Option<usize>)>,
) {
    let mut stack = vec![(root, outer)];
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
            && let Some(name) = callee_name(lang, node, source)
        {
            let row = name_row(lang, node);
            out.calls.push(ParsedCall {
                name,
                line: row + 1,
                text: shorten(lines.get(row).map_or("", |l| l.trim()), MAX_LINE_CHARS),
                caller: enclosing,
            });
        }
        if lang == Lang::Rust
            && let Some(inside) = macro_inside(node, source)
        {
            pending.push((Some(inside), enclosing));
        }
        for i in (0..node.named_child_count()).rev() {
            if let Some(child) = node.named_child(i as u32) {
                stack.push((child, enclosing));
            }
        }
    }
}

/// What to parse again for a macro call. `(a, b)` and `[a; n]` are expressions
/// as they stand; a braced body holds items, so its braces are left out.
fn macro_inside(node: Node, source: &str) -> Option<Range> {
    if node.kind() != "macro_invocation" {
        return None;
    }
    // These hold code that is written out or generated, not run here.
    let name = text(node.child_by_field_name("macro")?, source);
    let name = name.rsplit("::").next().unwrap_or_default();
    if matches!(
        name,
        "quote" | "quote_spanned" | "parse_quote" | "stringify"
    ) {
        return None;
    }
    let mut cursor = node.walk();
    let tokens = node
        .children(&mut cursor)
        .find(|c| c.kind() == "token_tree")?;
    let mut range = tokens.range();
    if source[tokens.byte_range()].starts_with('{') {
        let after = |p: Point| Point::new(p.row, p.column + 1);
        let before = |p: Point| Point::new(p.row, p.column.saturating_sub(1));
        range.start_byte += 1;
        range.start_point = after(range.start_point);
        range.end_byte -= 1;
        range.end_point = before(range.end_point);
    }
    // An empty range would mean the whole file to the parser.
    (range.start_byte < range.end_byte).then_some(range)
}

fn declaration(lang: Lang, node: Node, source: &str) -> Option<(String, &'static str)> {
    if let Some(kind) = lang.symbol_kind(node.kind()) {
        let name = match lang {
            Lang::C => c_name(node)?,
            _ => node.child_by_field_name("name")?,
        };
        // `class A::B` declares `B`.
        let name = match name.kind() {
            "scope_resolution" => name.child_by_field_name("name")?,
            _ => name,
        };
        return Some((text(name, source), kind));
    }
    // A function given a name by what holds it (JavaScript/TypeScript):
    // `const a = () => {}`, `b = () => {}` in a class, `{ c: () => {} }`,
    // `x.d = function () {}`.
    let (holder, value, kind) = match node.kind() {
        "variable_declarator" => ("name", "value", "function"),
        // TypeScript calls a field's name `name`, JavaScript `property`.
        "public_field_definition" => ("name", "value", "method"),
        "field_definition" => ("property", "value", "method"),
        "pair" => ("key", "value", "method"),
        "assignment_expression" => ("left", "right", "function"),
        _ => return None,
    };
    let value = node.child_by_field_name(value)?;
    if !matches!(
        value.kind(),
        "arrow_function" | "function_expression" | "generator_function"
    ) {
        return None;
    }
    let mut name = node.child_by_field_name(holder)?;
    if let Some(property) = name.child_by_field_name("property") {
        name = property;
    }
    let name = text(name, source);
    Some((name.trim_matches(['"', '\'']).to_string(), kind))
}

/// The name in a C declaration, which may be wrapped: `static int *f(void)`.
fn c_name(node: Node) -> Option<Node> {
    if matches!(node.kind(), "struct_specifier" | "enum_specifier") {
        // `struct s x;` only uses the type.
        node.child_by_field_name("body")?;
        return node.child_by_field_name("name");
    }
    let mut at = node.child_by_field_name("declarator")?;
    while !at.kind().ends_with("identifier") {
        at = at
            .child_by_field_name("declarator")
            .or_else(|| at.named_child(0))?;
    }
    Some(at)
}

/// The line holding the called name, which in a chain is not where the call starts.
fn name_row(lang: Lang, node: Node) -> usize {
    callee(lang, node).unwrap_or(node).start_position().row
}

/// The last identifier of the called expression: `a.b::c()` calls `c`.
fn callee_name(lang: Lang, node: Node, source: &str) -> Option<String> {
    let target = callee(lang, node)?;
    let kind = target.kind();
    let named = kind.ends_with("identifier")
        || (lang == Lang::Php && kind == "name")
        || (lang == Lang::Ruby && kind == "constant");
    // Written like functions, but part of the language.
    let construct = |name: &str| {
        lang == Lang::Php
            && ["isset", "empty", "exit", "die", "eval", "list", "unset"]
                .iter()
                .any(|c| name.eq_ignore_ascii_case(c))
    };
    named
        .then(|| text(target, source))
        .filter(|name| !construct(name))
}

/// The last name inside a type or path: `a.b.List<String>` names `List`.
fn last_name(mut node: Node) -> Node {
    loop {
        let inner = match node.kind() {
            "generic_type" => node.named_child(0),
            "generic_name" => node.named_child(0),
            "scoped_type_identifier" => node.named_child(node.named_child_count() as u32 - 1),
            "qualified_name" => node
                .child_by_field_name("name")
                .or_else(|| node.named_child(node.named_child_count() as u32 - 1)),
            "member_access_expression" | "member_binding_expression" => {
                node.child_by_field_name("name")
            }
            "conditional_access_expression" => {
                node.named_child(node.named_child_count() as u32 - 1)
            }
            _ => None,
        };
        match inner {
            Some(inner) => node = inner,
            None => return node,
        }
    }
}

fn callee(lang: Lang, node: Node) -> Option<Node> {
    match (lang, node.kind()) {
        (Lang::Java, "method_invocation") => return node.child_by_field_name("name"),
        (Lang::Java | Lang::CSharp, "object_creation_expression") => {
            return node.child_by_field_name("type").map(last_name);
        }
        (Lang::CSharp, "invocation_expression") => {
            return node.child_by_field_name("function").map(last_name);
        }
        (Lang::Php, "object_creation_expression") => {
            let mut cursor = node.walk();
            let name = node
                .named_children(&mut cursor)
                .find(|c| matches!(c.kind(), "name" | "qualified_name"));
            return name.map(last_name);
        }
        (Lang::Php, "function_call_expression") => {
            return node.child_by_field_name("function").map(last_name);
        }
        (Lang::Php, _) => return node.child_by_field_name("name"),
        (Lang::Ruby, _) => return node.child_by_field_name("method"),
        _ => {}
    }
    let mut target = if node.kind() == "type_conversion_expression" {
        // Only the generic form looks like a call: `[]byte(x)` is not one.
        let generic = node.child_by_field_name("type")?;
        if generic.kind() != "generic_type" {
            return None;
        }
        generic.child_by_field_name("type")?
    } else {
        node.child_by_field_name("function")
            .or_else(|| node.child_by_field_name("constructor"))?
    };
    loop {
        // `f(x)(y)` calls what `f` returns: `f` is counted by the inner call.
        if lang.is_call(target.kind()) {
            return None;
        }
        // `Map[int](x)` in Go is a generic call, written like an index.
        let index = (lang == Lang::Go && target.kind() == "index_expression").then_some("operand");
        let next = ["name", "property", "field", "attribute", "function"]
            .into_iter()
            .chain(index)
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
