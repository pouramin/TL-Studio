use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use tl_memory::Index;

struct Project(PathBuf);

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "tl-memory-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let project = Self(dir);
        for (path, body) in files {
            project.write(path, body);
        }
        project
    }

    fn write(&self, path: &str, body: &str) {
        let full = self.0.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, body).unwrap();
    }

    fn index(&self) -> Index {
        let mut index = Index::open(&self.0).unwrap();
        index.refresh().unwrap();
        index
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn every_supported_language_yields_symbols_and_calls() {
    let cases = [
        ("a.rs", "fn target() {}\nfn user() { target(); }\n"),
        (
            "a.py",
            "def target():\n    pass\n\ndef user():\n    target()\n",
        ),
        (
            "a.go",
            "package a\nfunc target() {}\nfunc user() { target() }\n",
        ),
        (
            "a.ts",
            "function target(): void {}\nconst user = () => { target(); };\n",
        ),
        (
            "a.tsx",
            "function target() { return <p/>; }\nfunction user() { return target(); }\n",
        ),
        (
            "a.js",
            "function target() {}\nclass C { user() { this.target(); } }\n",
        ),
    ];
    for (file, body) in cases {
        let project = Project::new(&[(file, body)]);
        let result = project.index().callers("target", 1, 10).unwrap();
        assert_eq!(result.definitions.len(), 1, "{file}");
        assert_eq!(result.calls.len(), 1, "{file}");
        assert_eq!(result.calls[0].caller.as_deref(), Some("user"), "{file}");
    }
}

#[test]
fn depth_follows_callers_of_callers_and_survives_cycles() {
    let project = Project::new(&[(
        "a.py",
        "def c():\n    a()\n\ndef b():\n    c()\n\ndef a():\n    b()\n",
    )]);
    let result = project.index().callers("c", 5, 50).unwrap();
    let chain: Vec<_> = result
        .calls
        .iter()
        .map(|c| (c.depth, c.caller.clone().unwrap()))
        .collect();
    assert_eq!(chain, [(1, "b".into()), (2, "a".into()), (3, "c".into())]);
}

#[test]
fn refresh_follows_edits_and_deletions() {
    let project = Project::new(&[("a.rs", "fn old() {}\n"), ("b.rs", "fn gone() {}\n")]);
    let mut index = project.index();
    assert_eq!(index.refresh().unwrap().updated, 0);

    project.write("a.rs", "fn renamed_function() {}\n");
    fs::remove_file(project.0.join("b.rs")).unwrap();
    let report = index.refresh().unwrap();
    assert_eq!((report.updated, report.removed), (1, 1));
    assert!(index.find("old", 10).unwrap().is_empty());
    assert!(index.find("gone", 10).unwrap().is_empty());
    assert_eq!(index.find("renamed", 10).unwrap().len(), 1);
}

#[test]
fn ignored_and_dependency_files_are_not_indexed() {
    let project = Project::new(&[
        (".gitignore", "secret/\n"),
        ("secret/a.rs", "fn hidden() {}\n"),
        ("node_modules/x/a.js", "function dependency() {}\n"),
        ("src/a.rs", "fn visible() {}\n"),
    ]);
    let index = project.index();
    assert!(index.find("hidden", 10).unwrap().is_empty());
    assert!(index.find("dependency", 10).unwrap().is_empty());
    assert_eq!(index.outline("./src/a.rs").unwrap().len(), 1);
}

#[cfg(unix)]
#[test]
fn links_leaving_the_project_are_not_followed() {
    let outside = Project::new(&[("a.rs", "fn outside() {}\n")]);
    let project = Project::new(&[]);
    std::os::unix::fs::symlink(&outside.0, project.0.join("link")).unwrap();
    assert!(project.index().find("outside", 10).unwrap().is_empty());

    std::os::unix::fs::symlink(&outside.0, project.0.join("other")).unwrap();
    fs::remove_dir_all(project.0.join(".tlstudio")).unwrap();
    std::os::unix::fs::symlink(&outside.0, project.0.join(".tlstudio")).unwrap();
    assert!(Index::open(&project.0).is_err());
}

#[test]
fn deeply_nested_source_does_not_overflow() {
    let body = format!("x = {}1{}\n", "f(".repeat(20_000), ")".repeat(20_000));
    let project = Project::new(&[("deep.py", &body)]);
    assert_eq!(project.index().callers("f", 1, 5).unwrap().calls.len(), 5);
}

#[test]
fn a_call_in_a_chain_reports_the_line_holding_its_name() {
    let project = Project::new(&[("a.ts", "builder\n  .first()\n  .target(1);\n")]);
    let calls = project.index().callers("target", 1, 5).unwrap().calls;
    assert_eq!((calls[0].line, calls[0].text.as_str()), (3, ".target(1);"));
}

#[test]
fn a_named_function_expression_is_the_caller() {
    let source = "export const make = () =>\n  wrap(function inner() {\n    target()\n  })\n";
    let project = Project::new(&[("a.ts", source)]);
    let calls = project.index().callers("target", 1, 5).unwrap().calls;
    assert_eq!(calls[0].caller.as_deref(), Some("inner"));
}

#[test]
fn a_class_field_holding_a_function_is_the_caller() {
    for file in ["a.ts", "a.js"] {
        let source = "class App {\n  request = () => {\n    target()\n  }\n}\n";
        let project = Project::new(&[(file, source)]);
        let calls = project.index().callers("target", 1, 5).unwrap().calls;
        assert_eq!(calls[0].caller.as_deref(), Some("request"), "{file}");
    }
}
