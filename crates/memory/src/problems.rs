//! Parts of a project that disagree: an import of nothing, a page script
//! looking for an element that is not there, a request no server answers, a
//! query of a column that does not exist. Only what the text settles; when in
//! doubt, nothing is said.

use crate::Lang;
use crate::links::{Target, exports, imports, resolve};
use crate::project::{Project, folder, join, lang_of, nodes, text, tree, unquote};
use regex::Regex;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use tree_sitter::Node;

const MAX_PROBLEMS: usize = 100;

#[derive(Debug, Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Problem {
    pub path: String,
    pub line: usize,
    /// `import`, `name`, `file`, `element`, `route`, `method`, `table`, `column`.
    pub kind: &'static str,
    pub message: String,
}

fn problem(path: &str, line: usize, kind: &'static str, message: String) -> Problem {
    Problem {
        path: path.into(),
        line,
        kind,
        message,
    }
}

fn pattern(p: &str) -> Regex {
    Regex::new(p).expect("a fixed pattern")
}

fn line_of(source: &str, at: usize) -> usize {
    source[..at].matches('\n').count() + 1
}

fn broken_imports(project: &Project, out: &mut Vec<Problem>) {
    let mut offered: HashMap<String, Option<HashSet<String>>> = HashMap::new();
    for (path, source) in &project.files {
        let Some(lang) = lang_of(path) else {
            continue;
        };
        for import in imports(lang, source) {
            match resolve(project, path, lang, &import.spec) {
                Target::Missing => out.push(problem(
                    path,
                    import.line,
                    "import",
                    format!("imports `{}`, which is not there", import.spec),
                )),
                Target::File(target) => {
                    let Some(content) = project.files.get(&target) else {
                        continue;
                    };
                    let Some(target_lang) = lang_of(&target) else {
                        continue;
                    };
                    let names = offered
                        .entry(target.clone())
                        .or_insert_with(|| exports(target_lang, content));
                    let Some(names) = names else {
                        continue;
                    };
                    for name in &import.names {
                        // A package also offers its own submodules.
                        let submodule = target.ends_with("__init__.py")
                            && [format!("{name}.py"), name.clone()].iter().any(|n| {
                                join(folder(&target), n).is_some_and(|p| project.exists(&p))
                            });
                        if !names.contains(name) && !submodule {
                            out.push(problem(
                                path,
                                import.line,
                                "name",
                                format!("imports `{name}` from `{target}`, which has no such name"),
                            ));
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

fn is_page(path: &str) -> bool {
    path.ends_with(".html") || path.ends_with(".htm")
}

fn missing_files(project: &Project, out: &mut Vec<Problem>) {
    let reference = pattern(
        r#"(?i)<(?:script|img|source|audio|video)\b[^>]*?\ssrc\s*=\s*["']([^"']*)["']|<link\b[^>]*?\shref\s*=\s*["']([^"']*)["']"#,
    );
    for (path, source) in project.files.iter().filter(|(p, _)| is_page(p)) {
        for found in reference.captures_iter(source) {
            let Some(target) = found.get(1).or_else(|| found.get(2)) else {
                continue;
            };
            let url = target.as_str().split(['?', '#']).next().unwrap_or_default();
            // Addresses, data and template placeholders are not files here.
            if url.is_empty()
                || url.contains(':')
                || url.starts_with("//")
                || url.contains(['{', '<', '$', '%'])
            {
                continue;
            }
            let bare = url.trim_start_matches('/');
            let here = if url.starts_with('/') {
                ""
            } else {
                folder(path)
            };
            let places = [here, "", "public", "static", folder(path)];
            // `/x/y.png` may be served from somewhere we do not know of: only
            // say so where the project does have the folder.
            let found_it = places
                .iter()
                .any(|dir| join(dir, bare).is_some_and(|p| project.exists(&p)))
                || url.starts_with('/')
                    && !places
                        .iter()
                        .any(|dir| join(dir, folder(bare)).is_some_and(|p| project.exists(&p)));
            if !found_it {
                out.push(problem(
                    path,
                    line_of(source, target.start()),
                    "file",
                    format!("loads `{url}`, which is not there"),
                ));
            }
        }
    }
}

fn missing_elements(project: &Project, out: &mut Vec<Problem>) {
    if !project.files.keys().any(|p| is_page(p)) {
        return;
    }
    let declared = pattern(
        r#"\bid\s*=\s*\\?["']([^"'\\$<{}]+)\\?["']|\bid\s*:\s*["']([^"'$]+)["']|setAttribute\(\s*["']id["']\s*,\s*["']([^"'$]+)["']"#,
    );
    // Ids made while running cannot be listed, so nothing is said at all.
    let made = pattern(
        r#"\.id\s*=\s*[^"'=\s]|\bid\s*=\s*\\?["'][^"']*(\$\{|\{\{|<%|<\?)|\bid=\{|setAttribute\(\s*["']id["']\s*,\s*[^"'\s]"#,
    );
    let used = pattern(
        r##"getElementById\(\s*["']([A-Za-z_][\w-]*)["']\s*\)|querySelector(?:All)?\(\s*["']#([A-Za-z_][\w-]*)"##,
    );
    let helper = pattern(
        r"(?:const|let|var)\s+(\$\w*)\s*=\s*\(?\s*(\w+)\s*\)?\s*=>\s*document\.getElementById\(\s*\w+\s*\)",
    );
    let mut ids = HashSet::new();
    for source in project.files.values() {
        if made.is_match(source) {
            return;
        }
        for found in declared.captures_iter(source) {
            ids.extend(
                found
                    .iter()
                    .skip(1)
                    .flatten()
                    .map(|m| m.as_str().to_string()),
            );
        }
    }
    for (path, source) in &project.files {
        if !matches!(
            lang_of(path),
            Some(Lang::JavaScript | Lang::TypeScript | Lang::Tsx)
        ) && !is_page(path)
        {
            continue;
        }
        let mut uses: Vec<(usize, String)> = used
            .captures_iter(source)
            .filter_map(|c| c.get(1).or_else(|| c.get(2)))
            .map(|m| (m.start(), m.as_str().to_string()))
            .collect();
        // `const $ = (id) => document.getElementById(id)` and then `$("x")`.
        if let Some(found) = helper.captures(source) {
            let call = pattern(&format!(
                r#"(?:^|[^\w$]){}\(\s*["']([A-Za-z_][\w-]*)["']\s*\)"#,
                regex::escape(&found[1])
            ));
            uses.extend(
                call.captures_iter(source)
                    .filter_map(|c| c.get(1))
                    .map(|m| (m.start(), m.as_str().to_string())),
            );
        }
        for (at, id) in uses {
            if !ids.contains(&id) {
                out.push(problem(
                    path,
                    line_of(source, at),
                    "element",
                    format!("looks for the element `#{id}`, which no page has"),
                ));
            }
        }
    }
}

#[derive(Debug)]
struct Route {
    /// `None` for any method.
    method: Option<String>,
    /// `*` stands for one part, `**` for the rest.
    parts: Vec<String>,
}

fn route_parts(path: &str) -> Vec<String> {
    let path = path.split(['?', '#']).next().unwrap_or_default();
    path.split('/')
        .filter(|p| !p.is_empty())
        .map(|p| {
            if p == "*" || p.starts_with("[...") || p.ends_with("...}") || p.starts_with("*") {
                "**".into()
            } else if p.starts_with([':', '{', '<', '[', '$']) || p.contains("${") {
                "*".into()
            } else {
                p.to_string()
            }
        })
        .collect()
}

const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];

/// The text of a node that is a plain or template string.
fn literal(node: Node, source: &str) -> Option<String> {
    matches!(
        node.kind(),
        "string" | "template_string" | "interpreted_string_literal"
    )
    .then(|| unquote(text(node, source)).to_string())
}

/// The routes the project's servers declare, and whether some are mounted
/// under a prefix, which is then not known.
fn routes(project: &Project) -> (Vec<Route>, bool) {
    let mut found = Vec::new();
    let mut mounted = false;
    let flask = pattern(
        r#"@\w+\.(get|post|put|patch|delete|route|websocket|api_route)\(\s*["'](/[^"']*)["']([^\n]*)"#,
    );
    let go =
        pattern(r#"\.(?:HandleFunc|Handle|GET|POST|PUT|PATCH|DELETE)\(\s*"([A-Z]+ )?(/[^"]*)""#);
    let method_name = pattern(r#"["'](GET|POST|PUT|PATCH|DELETE)["']"#);
    for (path, source) in &project.files {
        let parts: Vec<&str> = path.split('/').collect();
        // Next.js and its like make routes out of file names.
        if let Some(api) = parts.iter().position(|p| *p == "api")
            && api > 0
            && matches!(parts[api - 1], "pages" | "app" | "routes")
        {
            let mut route: Vec<&str> = parts[api..].to_vec();
            if let Some(file) = route.pop() {
                let stem = file.split('.').next().unwrap_or_default();
                if !matches!(stem, "route" | "index" | "+server") {
                    route.push(stem);
                }
            }
            found.push(Route {
                method: None,
                parts: route_parts(&route.join("/")),
            });
        }
        match lang_of(path) {
            Some(lang @ (Lang::JavaScript | Lang::TypeScript | Lang::Tsx))
                if ["('/", "(\"/", "(`/"].iter().any(|s| source.contains(s)) =>
            {
                let Some(tree) = tree(lang, source) else {
                    continue;
                };
                for node in nodes(&tree).filter(|n| n.kind() == "call_expression") {
                    let Some(function) = node.child_by_field_name("function") else {
                        continue;
                    };
                    let (Some(object), Some(property)) = (
                        function.child_by_field_name("object"),
                        function.child_by_field_name("property"),
                    ) else {
                        continue;
                    };
                    let owner = text(object, source);
                    let server = [
                        "app", "router", "server", "fastify", "route", "routes", "api",
                    ]
                    .iter()
                    .any(|s| owner.eq_ignore_ascii_case(s))
                        || owner.ends_with("Router")
                        || owner.starts_with("new Hono");
                    let arguments = node.child_by_field_name("arguments");
                    let first = arguments.and_then(|a| a.named_child(0));
                    let Some(url) = first.and_then(|f| literal(f, source)) else {
                        continue;
                    };
                    let verb = text(property, source);
                    if !server || !url.starts_with('/') {
                        continue;
                    }
                    // A handler besides the path tells a route from a request.
                    let handles = arguments.is_some_and(|a| a.named_child_count() > 1);
                    if matches!(verb, "use" | "route" | "basePath" | "register") {
                        mounted = true;
                    } else if handles && (METHODS.contains(&verb) || verb == "all") {
                        found.push(Route {
                            method: METHODS.contains(&verb).then(|| verb.to_uppercase()),
                            parts: route_parts(&url),
                        });
                    }
                }
            }
            Some(Lang::Python) => {
                mounted |= source.contains("url_prefix")
                    || source.contains("prefix=")
                    || source.contains(".mount(");
                for c in flask.captures_iter(source) {
                    let mut methods: Vec<Option<String>> = match &c[1] {
                        "route" | "api_route" => method_name
                            .captures_iter(&c[3])
                            .map(|m| Some(m[1].to_string()))
                            .collect(),
                        "websocket" => vec![None],
                        verb => vec![Some(verb.to_uppercase())],
                    };
                    // `methods=` may be on another line, or not there at all.
                    if methods.is_empty() {
                        methods.push(
                            (!c[3].contains("methods") && c[3].contains(')')).then(|| "GET".into()),
                        );
                    }
                    for method in methods {
                        found.push(Route {
                            method,
                            parts: route_parts(&c[2]),
                        });
                    }
                }
            }
            Some(Lang::Go) => {
                mounted |= source.contains("StripPrefix") || source.contains(".Group(");
                for c in go.captures_iter(source) {
                    let mut parts = route_parts(&c[2]);
                    // `/files/` serves everything below it.
                    if c[2].len() > 1 && c[2].ends_with('/') {
                        parts.push("**".into());
                    }
                    found.push(Route {
                        method: c.get(1).map(|m| m.as_str().trim().to_string()),
                        parts,
                    });
                }
            }
            _ => {}
        }
    }
    (found, mounted)
}

fn matches(route: &[String], asked: &[String], mounted: bool) -> bool {
    let from_start = |asked: &[String]| {
        for (i, part) in route.iter().enumerate() {
            if part == "**" {
                return true;
            }
            match asked.get(i) {
                Some(a) if part == "*" || a == "*" || a == part => {}
                _ => return false,
            }
        }
        asked.len() == route.len()
    };
    // Behind an unknown prefix only the end can be compared.
    match mounted {
        true => (0..=asked.len()).any(|skip| from_start(&asked[skip..])),
        false => from_start(asked),
    }
}

fn unanswered_requests(project: &Project, out: &mut Vec<Problem>) {
    let (routes, mounted) = routes(project);
    if routes.is_empty() {
        return;
    }
    for (path, source) in &project.files {
        let Some(lang @ (Lang::JavaScript | Lang::TypeScript | Lang::Tsx)) = lang_of(path) else {
            continue;
        };
        // Tests ask for things that are not there on purpose.
        if path.contains(".test.") || path.contains(".spec.") || path.contains("test/") {
            continue;
        }
        if !source.contains("fetch(") && !source.contains("axios.") {
            continue;
        }
        let Some(tree) = tree(lang, source) else {
            continue;
        };
        for node in nodes(&tree).filter(|n| n.kind() == "call_expression") {
            let Some(function) = node.child_by_field_name("function") else {
                continue;
            };
            let arguments = node.child_by_field_name("arguments");
            let argument = |i| arguments.and_then(|a| a.named_child(i));
            let method = match text(function, source) {
                "fetch" | "window.fetch" => match argument(1) {
                    None => Some("GET".to_string()),
                    // A method that is not written out could be any.
                    Some(options) if options.kind() == "object" => {
                        let written = text(options, source);
                        match written.split_once("method") {
                            None if !written.contains("...") => Some("GET".into()),
                            Some((_, rest)) => METHODS.iter().map(|m| m.to_uppercase()).find(|m| {
                                let rest = rest.trim_start_matches([':', ' ']);
                                rest.starts_with(&format!("\"{m}\""))
                                    || rest.starts_with(&format!("'{m}'"))
                            }),
                            None => None,
                        }
                    }
                    Some(_) => None,
                },
                name => match name.strip_prefix("axios.") {
                    Some(verb) if METHODS.contains(&verb) => Some(verb.to_uppercase()),
                    _ => continue,
                },
            };
            let Some(url) = argument(0).and_then(|a| literal(a, source)) else {
                continue;
            };
            if !url.starts_with('/') || url.starts_with("//") {
                continue;
            }
            let plain = url.split(['?', '#']).next().unwrap_or_default();
            let bare = plain.trim_start_matches('/');
            if !bare.is_empty()
                && ["", "public", "static"]
                    .iter()
                    .any(|d| join(d, bare).is_some_and(|p| project.root.join(p).is_file()))
            {
                continue;
            }
            let asked = route_parts(&url);
            let answering: Vec<&Route> = routes
                .iter()
                .filter(|r| matches(&r.parts, &asked, mounted))
                .collect();
            let line = node.start_position().row + 1;
            if answering.is_empty() {
                out.push(problem(
                    path,
                    line,
                    "route",
                    format!("requests `{plain}`, which no server route answers"),
                ));
            } else if let Some(method) = method
                && answering
                    .iter()
                    .all(|r| r.method.as_ref().is_some_and(|m| *m != method))
            {
                let has: Vec<&str> = answering
                    .iter()
                    .filter_map(|r| r.method.as_deref())
                    .collect();
                out.push(problem(
                    path,
                    line,
                    "method",
                    format!(
                        "sends {method} to `{plain}`, which only answers {}",
                        has.join(", ")
                    ),
                ));
            }
        }
    }
}

/// The names of the columns in the body of a `CREATE TABLE`.
fn columns(body: &str) -> Vec<String> {
    let mut depth = 0;
    let mut items = vec![String::new()];
    for c in body.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => break,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                items.push(String::new());
                continue;
            }
            _ => {}
        }
        if let Some(item) = items.last_mut() {
            item.push(c);
        }
    }
    let constraint = [
        "primary",
        "foreign",
        "unique",
        "constraint",
        "check",
        "index",
        "key",
        "exclude",
        "like",
    ];
    items
        .iter()
        .filter_map(|item| {
            let item: String = item
                .lines()
                .filter(|l| !l.trim_start().starts_with("--"))
                .collect::<Vec<_>>()
                .join(" ");
            let word = item.split_whitespace().next()?.split('(').next()?;
            let word = word.trim_matches(['"', '`', '[', ']']).to_lowercase();
            (!constraint.contains(&word.as_str()) && !word.is_empty()).then_some(word)
        })
        .collect()
}

/// SQL written in the project: whole `.sql` files, and strings in code.
fn queries(project: &Project) -> Vec<(&str, usize, String)> {
    let mut found = Vec::new();
    for (path, source) in &project.files {
        if path.ends_with(".sql") {
            found.push((path.as_str(), 1, source.clone()));
            continue;
        }
        let Some(lang) = lang_of(path) else {
            continue;
        };
        let upper = source.to_uppercase();
        if ![
            "SELECT ",
            "INSERT ",
            "UPDATE ",
            "DELETE ",
            "CREATE TABLE",
            "ALTER TABLE",
        ]
        .iter()
        .any(|w| upper.contains(w))
        {
            continue;
        }
        let Some(tree) = tree(lang, source) else {
            continue;
        };
        for node in nodes(&tree) {
            if node.kind().ends_with("string") || node.kind().ends_with("string_literal") {
                found.push((
                    path.as_str(),
                    node.start_position().row + 1,
                    unquote(text(node, source)).to_string(),
                ));
            }
        }
    }
    found
}

fn unknown_tables(project: &Project, out: &mut Vec<Problem>) {
    let create = pattern(
        r#"(?i)\bCREATE\s+(?:TEMP(?:ORARY)?\s+)?(?:VIRTUAL\s+)?(TABLE|VIEW)\s+(?:IF\s+NOT\s+EXISTS\s+)?[`"\[]?(?:\w+\.)?(\w+)[`"\]]?\s*(\(|AS\b|USING\b)"#,
    );
    let alter = pattern(
        r#"(?i)\bALTER\s+TABLE\s+[`"]?(\w+)[`"]?\s+(?:ADD\s+(?:COLUMN\s+)?(?:IF\s+NOT\s+EXISTS\s+)?[`"]?(\w+)|RENAME)"#,
    );
    let all = queries(project);
    // Table to its columns; `None` when they are not known.
    let mut tables: HashMap<String, Option<HashSet<String>>> = HashMap::new();
    for (_, _, sql) in &all {
        for c in create.captures_iter(sql) {
            let name = c[2].to_lowercase();
            let known = (c[1].eq_ignore_ascii_case("table") && &c[3] == "(")
                .then(|| {
                    c.get(0)
                        .map(|m| columns(&sql[m.end()..]).into_iter().collect())
                })
                .flatten();
            tables.insert(name, known);
        }
    }
    if tables.is_empty() {
        return;
    }
    for (_, _, sql) in &all {
        for c in alter.captures_iter(sql) {
            let table = c[1].to_lowercase();
            match (tables.get_mut(&table), c.get(2)) {
                (Some(Some(columns)), Some(column)) => {
                    columns.insert(column.as_str().to_lowercase());
                }
                // Renamed: its names can no longer be told.
                (Some(columns), None) => *columns = None,
                _ => {}
            }
        }
    }
    let starts = pattern(
        r"^\s*((SELECT|select)\s|(INSERT|insert)\s+((?i:OR)\s+\w+\s+)?(?i:INTO)\s|(UPDATE|update)\s+\w+\s+(?i:SET)\s|(DELETE|delete)\s+(?i:FROM)\s|(WITH|with)\s+\w+\s+(?i:AS))",
    );
    let named = pattern(r#"(?i)\b(?:FROM|JOIN|INTO|UPDATE)\s+[`"]?([A-Za-z_]\w*)[`"]?(\s*[.(])?"#);
    let insert = pattern(
        r#"(?i)\bINSERT\s+(?:OR\s+\w+\s+)?INTO\s+[`"]?(\w+)[`"]?\s*\(([^)]*)\)\s*(?:VALUES|SELECT)"#,
    );
    let update = pattern(r#"(?i)\bUPDATE\s+[`"]?(\w+)[`"]?\s+SET\s+[`"]?(\w+)[`"]?\s*="#);
    let common = pattern(r"(?i)\b(\w+)\s+AS\s*\(");
    let builtin = |t: &str| {
        t.starts_with("sqlite_")
            || t.starts_with("pg_")
            || [
                "information_schema",
                "dual",
                "excluded",
                "set",
                "select",
                "lateral",
                "unnest",
                "generate_series",
                "json_each",
            ]
            .contains(&t)
    };
    for (path, start, sql) in &all {
        let code = !path.ends_with(".sql");
        if code && !starts.is_match(sql) {
            continue;
        }
        let local: HashSet<String> = common
            .captures_iter(sql)
            .map(|c| c[1].to_lowercase())
            .collect();
        let at = |offset: usize| start + sql[..offset].matches('\n').count();
        if code {
            for c in named.captures_iter(sql) {
                let table = c[1].to_lowercase();
                // A schema name or a function call is not a table of ours.
                let after_insert = c[0].to_lowercase().starts_with("into");
                let qualified = c
                    .get(2)
                    .is_some_and(|m| m.as_str().trim() == "." || !after_insert);
                if !tables.contains_key(&table)
                    && !local.contains(&table)
                    && !builtin(&table)
                    && !qualified
                {
                    let offset = c.get(1).map_or(0, |m| m.start());
                    out.push(problem(
                        path,
                        at(offset),
                        "table",
                        format!("queries the table `{table}`, which nothing creates"),
                    ));
                }
            }
        }
        let mut wrong = |table: &str, column: &str, offset: usize| {
            let column = column
                .trim()
                .trim_matches(['"', '`', '[', ']'])
                .to_lowercase();
            let plain =
                !column.is_empty() && column.chars().all(|c| c.is_alphanumeric() || c == '_');
            if let Some(Some(known)) = tables.get(&table.to_lowercase())
                && plain
                && column != "rowid"
                && !known.contains(&column)
            {
                out.push(problem(
                    path,
                    at(offset),
                    "column",
                    format!(
                        "writes the column `{column}`, which the table `{table}` does not have"
                    ),
                ));
            }
        };
        for c in insert.captures_iter(sql) {
            let offset = c.get(2).map_or(0, |m| m.start());
            for column in c[2].split(',') {
                wrong(&c[1], column, offset);
            }
        }
        for c in update.captures_iter(sql) {
            wrong(&c[1], &c[2], c.get(2).map_or(0, |m| m.start()));
        }
    }
}

/// Test inputs, which are often broken on purpose.
fn fixture(path: &str) -> bool {
    path.split('/')
        .any(|p| matches!(p, "testdata" | "fixtures" | "__fixtures__"))
}

pub(crate) fn find(project: &Project) -> Vec<Problem> {
    let mut out = Vec::new();
    broken_imports(project, &mut out);
    missing_files(project, &mut out);
    missing_elements(project, &mut out);
    unanswered_requests(project, &mut out);
    unknown_tables(project, &mut out);
    out.retain(|p| !fixture(&p.path));
    out.sort();
    out.dedup();
    out.truncate(MAX_PROBLEMS);
    out
}
