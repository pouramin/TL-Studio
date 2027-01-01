//! Which file uses which: imports and what each module offers.

use crate::Lang;
use crate::project::{Project, folder, join, lang_of, nodes, text, tree, unquote};
use std::collections::HashSet;
use tree_sitter::Node;

#[derive(Debug, Clone)]
pub(crate) struct Import {
    pub line: usize,
    /// As written: `./util`, `react`, `..models`.
    pub spec: String,
    /// Names taken from it; `default` for a default import.
    pub names: Vec<String>,
}

fn is_script(lang: Lang) -> bool {
    matches!(lang, Lang::JavaScript | Lang::TypeScript | Lang::Tsx)
}

pub(crate) fn imports(lang: Lang, source: &str) -> Vec<Import> {
    let Some(tree) = tree(lang, source) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for node in nodes(&tree) {
        let line = node.start_position().row + 1;
        let string = |n: Node| unquote(text(n, source)).to_string();
        match node.kind() {
            "import_statement" | "export_statement" if is_script(lang) => {
                let Some(from) = node.child_by_field_name("source") else {
                    continue;
                };
                let mut names = Vec::new();
                for child in nodes_below(node) {
                    match child.kind() {
                        "import_specifier" | "export_specifier" => {
                            if let Some(name) = child.child_by_field_name("name") {
                                names.push(unquote(text(name, source)).to_string());
                            }
                        }
                        // `import x from`, whose clause holds a bare name.
                        "identifier"
                            if child.parent().is_some_and(|p| p.kind() == "import_clause") =>
                        {
                            names.push("default".into());
                        }
                        _ => {}
                    }
                }
                found.push(Import {
                    line,
                    spec: string(from),
                    names,
                });
            }
            "call_expression" if is_script(lang) => {
                let function = node.child_by_field_name("function");
                let loads = function.is_some_and(|f| {
                    f.kind() == "import"
                        || (f.kind() == "identifier" && text(f, source) == "require")
                });
                let first = node
                    .child_by_field_name("arguments")
                    .and_then(|a| a.named_child(0));
                if loads && let Some(first) = first.filter(|f| f.kind() == "string") {
                    found.push(Import {
                        line,
                        spec: string(first),
                        names: Vec::new(),
                    });
                }
            }
            "import_from_statement" if lang == Lang::Python => {
                let Some(module) = node.child_by_field_name("module_name") else {
                    continue;
                };
                let mut cursor = node.walk();
                let names = node
                    .children_by_field_name("name", &mut cursor)
                    .filter_map(|n| match n.kind() {
                        "aliased_import" => n.child_by_field_name("name"),
                        _ => Some(n),
                    })
                    .map(|n| text(n, source).to_string())
                    .collect();
                found.push(Import {
                    line,
                    spec: text(module, source).to_string(),
                    names,
                });
            }
            "import_statement" if lang == Lang::Python => {
                let mut cursor = node.walk();
                for name in node.children_by_field_name("name", &mut cursor) {
                    let name = name.child_by_field_name("name").unwrap_or(name);
                    found.push(Import {
                        line,
                        spec: text(name, source).to_string(),
                        names: Vec::new(),
                    });
                }
            }
            // Java, C# and PHP name what they use; C includes a file.
            "import_declaration" | "using_directive" | "namespace_use_declaration" => {
                let words: Vec<&str> = text(node, source)
                    .trim_end_matches(';')
                    .split_whitespace()
                    .collect();
                if let Some(spec) = words.last() {
                    found.push(Import {
                        line,
                        spec: spec.to_string(),
                        names: Vec::new(),
                    });
                }
            }
            "preproc_include" => {
                if let Some(path) = node.child_by_field_name("path")
                    && path.kind() == "string_literal"
                {
                    found.push(Import {
                        line,
                        spec: format!("./{}", string(path)),
                        names: Vec::new(),
                    });
                }
            }
            // Go and Rust imports.
            "import_spec" => {
                if let Some(path) = node.child_by_field_name("path") {
                    found.push(Import {
                        line,
                        spec: string(path),
                        names: Vec::new(),
                    });
                }
            }
            "use_declaration" if lang == Lang::Rust => {
                if let Some(path) = node.child_by_field_name("argument") {
                    found.push(Import {
                        line,
                        spec: text(path, source).split_whitespace().collect(),
                        names: Vec::new(),
                    });
                }
            }
            _ => {}
        }
    }
    found
}

fn nodes_below(top: Node) -> Vec<Node> {
    let mut all = vec![top];
    let mut at = 0;
    while at < all.len() {
        let node = all[at];
        at += 1;
        for i in 0..node.child_count() {
            all.extend(node.child(i));
        }
    }
    all
}

/// What an import that should be a file of the project turned out to be.
pub(crate) enum Target {
    /// Somewhere else: a library, or an alias we cannot follow.
    Outside,
    Missing,
    File(String),
    /// A folder or asset: there, with nothing to look into.
    Other,
}

pub(crate) fn resolve(project: &Project, from: &str, lang: Lang, spec: &str) -> Target {
    let file = |path: &str| project.root.join(path).is_file();
    if is_script(lang) || lang == Lang::C {
        if !(spec.starts_with("./") || spec.starts_with("../") || spec == "." || spec == "..") {
            return Target::Outside;
        }
        let spec = spec.split(['?', '#']).next().unwrap_or(spec);
        let Some(base) = join(folder(from), spec) else {
            return Target::Outside;
        };
        if file(&base) {
            return Target::File(base);
        }
        if lang == Lang::C {
            // Includes are often found through the compiler's search path.
            return Target::Outside;
        }
        let mut tries = Vec::new();
        // TypeScript writes `./x.js` for `./x.ts`.
        if let Some((stem, ext)) = base.rsplit_once('.')
            && matches!(ext, "js" | "jsx" | "mjs" | "cjs")
        {
            tries.extend(["ts", "tsx", "mts", "cts", "d.ts"].map(|e| format!("{stem}.{e}")));
        }
        for ext in [
            "ts", "tsx", "js", "jsx", "mjs", "cjs", "mts", "cts", "d.ts", "json", "vue", "svelte",
            "css",
        ] {
            tries.push(format!("{base}.{ext}"));
            tries.push(join(&base, &format!("index.{ext}")).unwrap_or_default());
        }
        if let Some(found) = tries.into_iter().find(|t| file(t)) {
            return Target::File(found);
        }
        // Built or generated files are not there until they are made.
        let made = base
            .split('/')
            .any(|p| matches!(p, "dist" | "build" | "out" | ".next") || p.contains("generated"));
        return match () {
            () if project.exists(&base) => Target::Other,
            () if made => Target::Outside,
            () => Target::Missing,
        };
    }
    if lang == Lang::Python {
        let dots = spec.chars().take_while(|c| *c == '.').count();
        if dots == 0 {
            return Target::Outside;
        }
        let up = "../".repeat(dots - 1);
        let rest = spec[dots..].replace('.', "/");
        let Some(base) = join(folder(from), &format!("{up}{rest}")) else {
            return Target::Outside;
        };
        let init = join(&base, "__init__.py").unwrap_or_default();
        let module = format!("{base}.py");
        return if !base.is_empty() && file(&module) {
            Target::File(module)
        } else if file(&init) {
            Target::File(init)
        } else if project.exists(&base) {
            Target::Other
        } else if [".so", ".pyd", ".pyi", ".pyx"]
            .iter()
            .any(|e| file(&format!("{base}{e}")))
        {
            Target::Outside
        } else {
            Target::Missing
        };
    }
    Target::Outside
}

/// The names a module makes available, or `None` when that cannot be told from
/// its text.
pub(crate) fn exports(lang: Lang, source: &str) -> Option<HashSet<String>> {
    let tree = tree(lang, source)?;
    let root = tree.root_node();
    if root.has_error() {
        return None;
    }
    let mut names = HashSet::new();
    let name_of = |n: Node| {
        n.child_by_field_name("name")
            .map(|n| text(n, source).to_string())
    };
    if lang == Lang::Python {
        if ["__getattr__", "globals()", "import *", "sys.modules"]
            .iter()
            .any(|w| source.contains(w))
        {
            return None;
        }
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            match node.kind() {
                "function_definition" | "class_definition" => {
                    names.extend(name_of(node));
                    continue;
                }
                "assignment" | "augmented_assignment" => {
                    if let Some(left) = node.child_by_field_name("left") {
                        names.extend(
                            nodes_below(left)
                                .iter()
                                .filter(|n| n.kind() == "identifier")
                                .map(|n| text(*n, source).to_string()),
                        );
                    }
                }
                "import_from_statement" | "import_statement" => {
                    for below in nodes_below(node) {
                        if matches!(below.kind(), "identifier") {
                            names.insert(text(below, source).to_string());
                        }
                    }
                }
                _ => {}
            }
            for i in 0..node.named_child_count() {
                stack.extend(node.named_child(i as u32));
            }
        }
        return Some(names);
    }
    if !is_script(lang) || source.contains("module.exports") || source.contains("exports.") {
        return None;
    }
    let mut any = false;
    for node in nodes(&tree) {
        if node.kind() != "export_statement" {
            continue;
        }
        any = true;
        let mut cursor = node.walk();
        let words: Vec<&str> = node.children(&mut cursor).map(|c| c.kind()).collect();
        // `export * from` offers what another file does; `export =` anything.
        if words.contains(&"=") || (words.contains(&"*") && !words.contains(&"namespace_export")) {
            return None;
        }
        if words.contains(&"default") {
            names.insert("default".into());
        }
        for below in nodes_below(node) {
            match below.kind() {
                "export_specifier" => {
                    let as_name = below.child_by_field_name("alias");
                    let shown = as_name.or_else(|| below.child_by_field_name("name"));
                    names.extend(shown.map(|n| unquote(text(n, source)).to_string()));
                }
                "namespace_export" => {
                    names.extend(below.named_child(0).map(|n| text(n, source).to_string()));
                }
                _ => {}
            }
        }
        let mut declared = node.child_by_field_name("declaration");
        while let Some(d) = declared {
            declared = None;
            match d.kind() {
                // `export declare const x` wraps the declaration.
                "ambient_declaration" => declared = d.named_child(0),
                "lexical_declaration" | "variable_declaration" => {
                    for i in 0..d.named_child_count() {
                        let Some(name) = d
                            .named_child(i as u32)
                            .and_then(|v| v.child_by_field_name("name"))
                        else {
                            continue;
                        };
                        names.extend(
                            nodes_below(name)
                                .iter()
                                .filter(|n| n.kind().contains("identifier") && n.child_count() == 0)
                                .map(|n| text(*n, source).to_string()),
                        );
                    }
                }
                _ => names.extend(name_of(d)),
            }
        }
    }
    any.then_some(names)
}

/// A file's imports and the files that import it.
#[derive(Debug, Default)]
pub struct Dependencies {
    /// Line, what is imported, and the project file it is, if one.
    pub imports: Vec<(usize, String, Option<String>)>,
    /// Files that import this one, with the line.
    pub imported_by: Vec<(String, usize)>,
}

pub(crate) fn dependencies(project: &Project, path: &str) -> Dependencies {
    let mut out = Dependencies::default();
    for (from, source) in &project.files {
        let Some(lang) = lang_of(from) else {
            continue;
        };
        for import in imports(lang, source) {
            let target = match resolve(project, from, lang, &import.spec) {
                Target::File(found) => Some(found),
                _ => None,
            };
            if target.as_deref() == Some(path) {
                out.imported_by.push((from.clone(), import.line));
            }
            if from == path {
                out.imports.push((import.line, import.spec, target));
            }
        }
    }
    out
}

/// Where a name is used without being called or declared there: passed on,
/// stored, exported. With `callers`, everything a rename must touch.
pub(crate) fn mentions(
    project: &Project,
    name: &str,
    limit: usize,
) -> Vec<(String, usize, String)> {
    let mut found = Vec::new();
    for (path, source) in &project.files {
        if !source.contains(name) {
            continue;
        }
        let Some(lang) = lang_of(path) else {
            continue;
        };
        let Some(tree) = tree(lang, source) else {
            continue;
        };
        let mut lines = HashSet::new();
        for node in nodes(&tree) {
            let named = node.child_count() == 0
                && (node.kind().ends_with("identifier") || node.kind() == "name")
                && text(node, source) == name;
            if !named {
                continue;
            }
            let Some(parent) = node.parent() else {
                continue;
            };
            let field = |f: &str| parent.child_by_field_name(f) == Some(node);
            let is_call = lang.is_call(parent.kind()) && (field("function") || field("name"));
            let method_call = parent.parent().is_some_and(|g| {
                lang.is_call(g.kind()) && g.child_by_field_name("function") == Some(parent)
            }) && (field("property") || field("field") || field("attribute"));
            let declares = field("name") && lang.symbol_kind(parent.kind()).is_some();
            let row = node.start_position().row;
            if !is_call && !method_call && !declares && lines.insert(row) {
                let line = source.lines().nth(row).unwrap_or_default().trim();
                let line: String = line.chars().take(120).collect();
                found.push((path.clone(), row + 1, line));
                if found.len() == limit {
                    return found;
                }
            }
        }
    }
    found
}
