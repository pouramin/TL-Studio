//! Planted contradictions must be found, and the right code beside them left
//! alone. Each project here holds both.

use std::fs;
use std::path::PathBuf;

struct Project(PathBuf);

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("tl-problems-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for (file, content) in files {
            let path = dir.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        Self(dir)
    }

    /// Each problem as `path:line kind`.
    fn found(&self) -> Vec<String> {
        tl_memory::problems(&self.0)
            .iter()
            .map(|p| format!("{}:{} {}", p.path, p.line, p.kind))
            .collect()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn assert_found(project: &Project, mut expected: Vec<&str>) {
    let mut found = project.found();
    found.sort();
    expected.sort();
    assert_eq!(found, expected, "{:#?}", tl_memory::problems(&project.0));
}

#[test]
fn imports_of_things_that_are_not_there() {
    let project = Project::new(
        "imports",
        &[
            (
                "src/a.ts",
                "import { one, two } from './b';\n\
                 import gone from './missing';\n\
                 import './style.css';\n\
                 import { x } from './c.js';\n\
                 import React from 'react';\n\
                 import d, { e } from './d';\n\
                 import y from '../dist/made';\n",
            ),
            ("src/b.ts", "export const one = 1;\n"),
            ("src/style.css", ""),
            ("src/c.ts", "export function x() {}\n"),
            ("src/d.js", "module.exports = {};\n"),
            ("pkg/__init__.py", "from .a import thing\n"),
            ("pkg/a.py", "thing = 1\nif True:\n    other = 2\n"),
            (
                "pkg/b.py",
                "from .a import thing, other, nothing\nfrom . import a\nfrom .nowhere import x\n",
            ),
        ],
    );
    assert_found(
        &project,
        vec![
            "pkg/b.py:1 name",
            "pkg/b.py:3 import",
            "src/a.ts:1 name",
            "src/a.ts:2 import",
        ],
    );
}

#[test]
fn pages_and_their_scripts_disagree() {
    let project = Project::new(
        "pages",
        &[
            (
                "index.html",
                "<link rel=stylesheet href=\"style.css\">\n\
                 <link href=\"https://example.com/x.css\">\n\
                 <img src=\"logo.png\">\n\
                 <div id=\"list\"></div>\n\
                 <script src=\"app.js\"></script>\n",
            ),
            ("style.css", ""),
            (
                "app.js",
                "const $ = (id) => document.getElementById(id);\n\
                 $('list').append(document.querySelector('#total'));\n\
                 $('count');\n\
                 document.createElement('p').id = 'made';\n",
            ),
        ],
    );
    // `.id = 'made'` is a literal, but any assignment to `.id` is not followed.
    assert_found(
        &project,
        vec!["app.js:2 element", "app.js:3 element", "index.html:3 file"],
    );
}

#[test]
fn nothing_is_said_of_ids_made_while_running() {
    let project = Project::new(
        "made-ids",
        &[
            ("index.html", "<div></div>"),
            (
                "app.js",
                "el.innerHTML = `<div id=\"row-${n}\">`;\ndocument.getElementById('row-1');\n",
            ),
        ],
    );
    assert_found(&project, vec![]);
}

#[test]
fn requests_no_route_answers() {
    let project = Project::new(
        "routes",
        &[
            (
                "server.js",
                "app.get('/api/users', list);\n\
                 app.get('/api/users/:id', one);\n\
                 app.post('/api/login', login);\n",
            ),
            (
                "public/app.js",
                "fetch('/api/users');\n\
                 fetch(`/api/users/${id}?full=1`);\n\
                 fetch('/api/login', { method: 'POST', body });\n\
                 fetch('/api/login');\n\
                 fetch('/api/logout', { method: 'POST' });\n\
                 fetch('/data.json');\n\
                 fetch('https://example.com/api/x');\n\
                 fetch(url);\n",
            ),
            ("public/data.json", "{}"),
        ],
    );
    assert_found(
        &project,
        vec!["public/app.js:4 method", "public/app.js:5 route"],
    );
}

#[test]
fn python_routes_and_a_mounted_prefix() {
    let project = Project::new(
        "fastapi",
        &[
            (
                "api.py",
                "router = APIRouter(prefix=\"/api\")\n\
                 @router.get(\"/items/{item_id}\")\ndef one(item_id): pass\n\
                 @router.post(\"/items\")\ndef add(): pass\n",
            ),
            (
                "web/app.js",
                "fetch('/api/items/3');\nfetch('/api/items', {method: 'POST'});\nfetch('/api/orders');\n",
            ),
        ],
    );
    assert_found(&project, vec!["web/app.js:3 route"]);
}

#[test]
fn queries_of_what_the_schema_lacks() {
    let project = Project::new(
        "sql",
        &[
            (
                "schema.sql",
                "CREATE TABLE users (\n  id INTEGER PRIMARY KEY,\n  name TEXT NOT NULL,\n  UNIQUE (name)\n);\n\
                 ALTER TABLE users ADD COLUMN email TEXT;\n",
            ),
            (
                "db.py",
                "a = \"SELECT name FROM users WHERE id = ?\"\n\
                 b = \"INSERT INTO users (name, email, age) VALUES (?, ?, ?)\"\n\
                 c = \"SELECT * FROM orders\"\n\
                 d = \"UPDATE users SET nick = ? WHERE id = ?\"\n\
                 e = \"Select a file from the list\"\n\
                 f = \"WITH t AS (SELECT 1) SELECT * FROM t, sqlite_master\"\n",
            ),
        ],
    );
    assert_found(
        &project,
        vec!["db.py:2 column", "db.py:3 table", "db.py:4 column"],
    );
}

#[test]
fn dependencies_and_mentions() {
    let project = Project::new(
        "deps",
        &[
            ("a.ts", "export function go() {}\n"),
            (
                "b.ts",
                "import { go } from './a';\nsetTimeout(go, 1);\ngo();\nconst x = { run: go };\n",
            ),
        ],
    );
    let deps = tl_memory::dependencies(&project.0, "a.ts");
    assert_eq!(deps.imported_by, vec![("b.ts".to_string(), 1)]);
    let deps = tl_memory::dependencies(&project.0, "b.ts");
    assert_eq!(
        deps.imports,
        vec![(1, "./a".to_string(), Some("a.ts".to_string()))]
    );
    let lines: Vec<usize> = tl_memory::mentions(&project.0, "go", 20)
        .iter()
        .filter(|(path, ..)| path == "b.ts")
        .map(|(_, line, _)| *line)
        .collect();
    assert_eq!(lines, vec![1, 2, 4]);
}
