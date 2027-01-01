//! Finds the commands that say whether a project still works, from the files
//! the project's own tools read.

use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// Run in this folder, relative to the project.
    pub folder: String,
    pub command: String,
    /// What the command stands for when it is defined by the project, such as
    /// a package.json script. A task that changes it is reported.
    pub meaning: String,
}

impl Check {
    pub fn new(folder: &str, command: impl Into<String>) -> Self {
        Self {
            folder: folder.into(),
            command: command.into(),
            meaning: String::new(),
        }
    }

    pub fn label(&self) -> String {
        match self.folder.as_str() {
            "" => self.command.clone(),
            folder => format!("{folder}: {}", self.command),
        }
    }
}

/// The checks of the project, or of its first-level folders when the top has
/// none of its own.
pub fn detect(root: &Path) -> Vec<Check> {
    let top = in_folder(root, "");
    if !top.is_empty() {
        return top;
    }
    let mut folders: Vec<String> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.') && n != "node_modules" && n != "vendor")
        .collect();
    folders.sort();
    folders
        .iter()
        .flat_map(|folder| in_folder(&root.join(folder), folder))
        .collect()
}

fn in_folder(dir: &Path, folder: &str) -> Vec<Check> {
    let has = |name: &str| dir.join(name).exists();
    let mut found = Vec::new();
    let mut add = |command: &str| found.push(Check::new(folder, command));
    if has("Cargo.toml") {
        add("cargo test");
    }
    if has("go.mod") {
        add("go vet ./...");
        add("go test ./...");
    }
    let python = if cfg!(windows) { "python" } else { "python3" };
    let python_project = ["pyproject.toml", "setup.py", "requirements.txt"]
        .iter()
        .any(|f| has(f));
    let python_files = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.path().extension().is_some_and(|x| x == "py"));
    if python_project || python_files {
        // Every file must at least parse.
        add(&format!("{python} -m compileall -q ."));
        let configured = has("pytest.ini")
            || fs::read_to_string(dir.join("pyproject.toml"))
                .is_ok_and(|s| s.contains("[tool.pytest"));
        if configured {
            add(&format!("{python} -m pytest -q"));
        }
    }
    found.extend(node_checks(dir, folder));
    found
}

fn node_checks(dir: &Path, folder: &str) -> Vec<Check> {
    let Ok(manifest) = fs::read_to_string(dir.join("package.json")) else {
        return Vec::new();
    };
    let manifest: serde_json::Value = serde_json::from_str(&manifest).unwrap_or_default();
    let has = |name: &str| dir.join(name).exists();
    let manager = if has("pnpm-lock.yaml") {
        "pnpm"
    } else if has("yarn.lock") {
        "yarn"
    } else if has("bun.lockb") || has("bun.lock") {
        "bun"
    } else {
        "npm"
    };
    let scripts = &manifest["scripts"];
    let mut found: Vec<Check> = ["typecheck", "build", "test"]
        .iter()
        .filter_map(|name| {
            let script = scripts[name].as_str()?;
            // The placeholder `npm init` writes always fails.
            if script.contains("no test specified") {
                return None;
            }
            let mut check = Check::new(folder, format!("{manager} run {name}"));
            check.meaning = script.to_string();
            Some(check)
        })
        .collect();
    if scripts["typecheck"].is_null() && has("tsconfig.json") && has("node_modules/.bin/tsc") {
        found.insert(0, Check::new(folder, "npx --no-install tsc --noEmit"));
    }
    found
}
