//! What the model can do in a project. Every path is kept inside the project,
//! and commands run only when the person allows them.

use crate::audit;
use crate::catalog;
use crate::checks::{self, Check};
use crate::git::GitGuard;
use crate::lsp;
use crate::mcp;
use crate::site;
use crate::{ToolCall, ToolOutput, ToolSpec, sandbox};
use ignore::WalkBuilder;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::collections::HashSet;
use std::fmt::Write;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tl_memory::{Index, render};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

const MAX_READ_LINES: usize = 400;
const MAX_LINE_CHARS: usize = 500;
const MAX_FILE_BYTES: u64 = 1_000_000;
const MAX_LIST: usize = 500;
const MAX_HITS: usize = 100;
const MAX_SYMBOLS: usize = 50;
const MAX_DEPTH: usize = 5;
const MAX_COMMAND_OUTPUT: usize = 20_000;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(300);

/// Asked before a command runs.
pub type Approve = Box<dyn FnMut(&str) -> bool>;

/// Puts a question, with suggested answers, to the person. `None` if they did
/// not answer.
pub type Question = Box<dyn FnMut(&str, &[String]) -> Option<String>>;

/// Offered only where there is a person to answer.
pub fn question_spec() -> ToolSpec {
    ToolSpec {
        name: "ask_user",
        description: "Ask the person one short question and wait for the answer. Only for a \
                      choice that changes what you build and that you cannot reasonably make \
                      yourself; offer up to four likely answers.",
        schema: json!({"type": "object",
            "properties": {"question": {"type": "string"},
                           "options": {"type": "array", "items": {"type": "string"}}},
            "required": ["question"], "additionalProperties": false}),
    }
}

pub struct Toolbox {
    root: PathBuf,
    index: Index,
    approve: Approve,
    question: Option<Question>,
    /// Commands run confined, and then without asking unless they want the network.
    sandboxed: bool,
    /// What must pass before a task that changed files counts as done.
    checks: Vec<Check>,
    /// Whether the web app, if there is one, is opened and examined.
    web_audit: bool,
    pub(crate) catalog: catalog::Catalog,
    /// The contradictions that were there before the task, if they are to be
    /// checked: only new ones are its doing.
    known_problems: Option<HashSet<ProblemKey>>,
}

/// A contradiction without its line, which editing elsewhere moves.
type ProblemKey = (String, &'static str, String);

fn problem_key(p: &tl_memory::Problem) -> ProblemKey {
    (p.path.clone(), p.kind, p.message.clone())
}

/// How one check went.
#[derive(Debug, Clone)]
pub struct Checked {
    pub label: String,
    pub passed: bool,
    /// The end of what it printed, or why it did not run.
    pub output: String,
    /// `false` when the person did not let it run.
    pub ran: bool,
}

/// The name the browser check reports under.
pub const BROWSER_CHECK: &str = "browser check";
pub const CONSISTENCY_CHECK: &str = "consistency check";
/// How the result of `try_app` begins, so a page can show it to the person.
pub const TRIAL: &str = "App trial: ";
const MAX_MENTIONS: usize = 15;

pub fn specs() -> Vec<ToolSpec> {
    fn spec(
        name: &'static str,
        description: &'static str,
        props: Value,
        required: &[&str],
    ) -> ToolSpec {
        ToolSpec {
            name,
            description,
            schema: json!({"type": "object", "properties": props,
                           "required": required, "additionalProperties": false}),
        }
    }
    let text = json!({"type": "string"});
    let number = json!({"type": "integer", "minimum": 1});
    vec![
        spec(
            "find_symbol",
            "Where functions and types are defined, by name or part of it.",
            json!({"query": text}),
            &["query"],
        ),
        spec(
            "outline",
            "The functions and types of one file, without reading it.",
            json!({"path": text}),
            &["path"],
        ),
        spec(
            "callers",
            "Every call site of a function, with its source line; use instead of text search. \
             depth > 1 also follows callers of callers. Matched by name.",
            json!({"name": text, "depth": number}),
            &["name"],
        ),
        spec(
            "search",
            "Lines matching a regular expression, in the project or under a path.",
            json!({"pattern": text, "path": text}),
            &["pattern"],
        ),
        spec(
            "list_files",
            "Files of the project or of a folder.",
            json!({"path": text}),
            &[],
        ),
        spec(
            "read_file",
            "Numbered lines of a file. Read only the range you need.",
            json!({"path": text, "start": number, "end": number}),
            &["path"],
        ),
        spec(
            "edit_lines",
            "Change many lines in many files at once, without reading the files: take path, line \
             and text from callers or search. In each line, `old` (which must occur exactly once \
             there) becomes `new`. Nothing is changed unless every edit applies.",
            json!({"edits": {"type": "array", "items": {"type": "object",
                "properties": {"path": text, "line": number, "old": text, "new": text},
                "required": ["path", "line", "old", "new"], "additionalProperties": false}}}),
            &["edits"],
        ),
        spec(
            "edit_file",
            "Replace a block of text that occurs exactly once in a file.",
            json!({"path": text, "old": text, "new": text}),
            &["path", "old", "new"],
        ),
        spec(
            "write_file",
            "Create a file, or replace all of it.",
            json!({"path": text, "content": text}),
            &["path", "content"],
        ),
        spec(
            "run_command",
            "Run a shell command in the project, for example to build or test. It may run in a \
             sandbox without network; set network to true only when it needs it (installing \
             packages), and the person is then asked. The person may refuse.",
            json!({"command": text, "network": {"type": "boolean"}}),
            &["command"],
        ),
        spec(
            "try_app",
            "Prove the web app works: do steps in a real browser, as a person would, and check \
             what appears. Actions: click, type (with value), enter, reload, expect and \
             expect_gone (value is the text). target is a CSS selector or the words on or \
             beside the element.",
            json!({"steps": {"type": "array", "items": {"type": "object",
                "properties": {"action": text, "target": text, "value": text},
                "required": ["action"], "additionalProperties": false}}}),
            &["steps"],
        ),
        spec(
            catalog::NAME,
            "Further tools: a browser check of the web app, safe templates, a real browser to              drive, and more. No arguments lists them; name describes one; name and arguments              runs it.",
            json!({"name": text, "arguments": {"type": "object"}}),
            &[],
        ),
    ]
}

#[derive(Deserialize)]
struct Query {
    query: String,
}
#[derive(Deserialize)]
struct PathArg {
    path: String,
}
#[derive(Deserialize)]
struct CallersArg {
    name: String,
    depth: Option<usize>,
}
#[derive(Deserialize)]
struct SearchArg {
    pattern: String,
    path: Option<String>,
}
#[derive(Deserialize)]
struct ListArg {
    path: Option<String>,
}
#[derive(Deserialize)]
struct ReadArg {
    path: String,
    start: Option<usize>,
    end: Option<usize>,
}
#[derive(Deserialize)]
struct LineEdits {
    edits: Vec<LineEdit>,
}
#[derive(Deserialize)]
struct LineEdit {
    path: String,
    line: usize,
    old: String,
    new: String,
}
#[derive(Deserialize)]
struct FileEdit {
    path: String,
    old: String,
    new: String,
}
#[derive(Deserialize)]
struct FileContent {
    path: String,
    content: String,
}
#[derive(Deserialize)]
struct MoreArg {
    name: Option<String>,
    arguments: Option<Value>,
}
#[derive(Deserialize)]
struct Trial {
    steps: Vec<audit::Step>,
}
#[derive(Deserialize)]
struct CommandArg {
    command: String,
    #[serde(default)]
    network: bool,
}

fn arg<T: DeserializeOwned>(input: Value) -> Result<T, String> {
    serde_json::from_value(input).map_err(|e| format!("Bad arguments: {e}"))
}

fn fail(error: impl std::fmt::Display) -> String {
    error.to_string()
}

impl Toolbox {
    pub fn open(root: &Path, approve: Approve) -> Result<Self, String> {
        let root = fs::canonicalize(root).map_err(|e| format!("{}: {e}", root.display()))?;
        let index = Index::open(&root).map_err(fail)?;
        Ok(Self {
            root,
            index,
            approve,
            question: None,
            sandboxed: false,
            checks: Vec::new(),
            web_audit: false,
            catalog: catalog::Catalog {
                servers: catalog::default_servers(),
                ..Default::default()
            },
            known_problems: None,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Confines commands, where this system can. Returns whether it can.
    pub fn use_sandbox(&mut self) -> bool {
        self.sandboxed = sandbox::available(&self.root);
        self.sandboxed
    }

    /// Replaces the checks; by default there are none.
    pub fn set_checks(&mut self, checks: Vec<Check>) {
        self.checks = checks;
    }

    pub fn checks(&self) -> &[Check] {
        &self.checks
    }

    /// Replaces the outside tool servers the model can ask for.
    pub fn set_servers(&mut self, servers: Vec<mcp::Server>) {
        self.catalog.servers = servers;
    }

    /// Errors in one file from an installed language server, which is run the
    /// way commands are: confined where possible, and asked about where not.
    pub(crate) async fn diagnostics(&mut self, path: &str) -> Result<String, String> {
        let file = fs::canonicalize(self.root.join(path)).map_err(|e| format!("{path}: {e}"))?;
        let relative = file
            .strip_prefix(&self.root)
            .map_err(|_| "that file is outside the project")?
            .to_string_lossy()
            .replace('\\', "/");
        if off_limits(Path::new(&relative)) {
            return Err(format!("{path} may not be read"));
        }
        let server = lsp::server_for(&relative)
            .ok_or("no language server is used for this kind of file; run the checks instead")?;
        let program = lsp::installed(server.command).ok_or_else(|| {
            format!(
                "{} is not installed. The person can install it with: {}",
                server.command, server.install
            )
        })?;
        if !self.sandboxed && !self.ask(&format!("start language server: {}", server.command)) {
            return Err("The person did not allow the language server.".into());
        }
        lsp::diagnostics(
            &program,
            server.args,
            server.language,
            &self.root,
            &relative,
            self.sandboxed,
        )
        .await
    }

    pub(crate) fn ask(&mut self, what: &str) -> bool {
        (self.approve)(what)
    }

    /// Notes the contradictions there are now, so that `check` also reports
    /// any that appear later.
    pub fn remember_problems(&mut self) {
        let now = tl_memory::problems(&self.root);
        self.known_problems = Some(now.iter().map(problem_key).collect());
    }

    fn new_problems(&self) -> Option<Checked> {
        let known = self.known_problems.as_ref()?;
        let mut new = tl_memory::problems(&self.root);
        new.retain(|p| !known.contains(&problem_key(p)));
        Some(Checked {
            label: CONSISTENCY_CHECK.into(),
            passed: new.is_empty(),
            output: format!(
                "Parts of the project now disagree. If one is intended, say why.\n{}",
                render::problems(&new)
            ),
            ran: true,
        })
    }

    /// Also examine the web app when checking, if the project holds one.
    pub fn use_web_audit(&mut self) {
        self.web_audit = true;
    }

    /// Whether `check` would have anything to do.
    pub fn has_checks(&self) -> bool {
        !self.checks.is_empty()
            || self.known_problems.is_some()
            || (self.web_audit && site::site_root(&self.root).is_some())
    }

    /// Runs the browser check now, whether or not it is part of `check`.
    pub async fn audit(&self) -> Option<Checked> {
        let dir = site::site_root(&self.root)?;
        let root = self.root.clone();
        let done = tokio::task::spawn_blocking(move || audit::audit(&root, &dir)).await;
        let label = BROWSER_CHECK.to_string();
        Some(match done.map_err(|e| e.to_string()).and_then(|r| r) {
            Ok(report) => Checked {
                label,
                passed: report.passed(),
                output: report.text(),
                ran: true,
            },
            // A browser that will not start is not the app's fault.
            Err(why) => Checked {
                label,
                passed: false,
                output: why,
                ran: false,
            },
        })
    }

    async fn try_app(&self, trial: Trial) -> Result<String, String> {
        let dir = site::site_root(&self.root).ok_or("there is no web app to try here")?;
        let done = tokio::task::spawn_blocking(move || audit::try_app(&dir, &trial.steps)).await;
        let (passed, report) = done.map_err(fail)??;
        let verdict = if passed { "passed" } else { "FAILED" };
        Ok(format!("{TRIAL}{verdict}\n{report}"))
    }

    /// Runs every check. In the sandbox they get no network at first; a failed
    /// one is tried again with it only if the person agrees.
    pub async fn check(&mut self) -> Vec<Checked> {
        let mut all = Vec::new();
        for check in self.checks.clone() {
            let folder = self.root.join(&check.folder);
            let label = check.label();
            let first = if self.sandboxed {
                Some(self.execute(&check.command, &folder, Some(false)).await)
            } else if (self.approve)(&described(&label, &check.command, &folder)) {
                Some(self.execute(&check.command, &folder, None).await)
            } else {
                None
            };
            let mut offline = self.sandboxed;
            let last = match first {
                Some(Ok(Ran { success: false, .. }))
                    if self.sandboxed
                        && (self.approve)(&format!("{label} (again, with network)")) =>
                {
                    offline = false;
                    Some(self.execute(&check.command, &folder, Some(true)).await)
                }
                other => other,
            };
            all.push(match last {
                Some(Ok(ran)) => Checked {
                    label,
                    passed: ran.success,
                    output: match offline && !ran.success {
                        // Or the model "fixes" code that is not broken.
                        true => format!(
                            "{}(Run in a sandbox without network. If this failed only because \
                             a connection was blocked, say so and do not change the code.)\n",
                            ran.text
                        ),
                        false => ran.text,
                    },
                    ran: true,
                },
                Some(Err(why)) => Checked {
                    label,
                    passed: false,
                    output: why,
                    ran: true,
                },
                None => Checked {
                    label,
                    passed: false,
                    output: "the person did not allow it".into(),
                    ran: false,
                },
            });
        }
        all.extend(self.new_problems());
        // After the others, so that it sees what the build just made.
        if self.web_audit
            && let Some(checked) = self.audit().await
        {
            all.push(checked);
        }
        all
    }

    /// The checks the project declares now, added to the ones from before.
    pub fn detect_checks(&mut self) -> Vec<String> {
        let mut changed = Vec::new();
        for found in checks::detect(&self.root) {
            match self
                .checks
                .iter()
                .find(|c| c.folder == found.folder && c.command == found.command)
            {
                Some(known) if known.meaning != found.meaning => changed.push(found.label()),
                Some(_) => {}
                None => self.checks.push(found),
            }
        }
        changed
    }

    pub fn set_question(&mut self, question: Question) {
        self.question = Some(question);
    }

    fn ask_user(&mut self, input: Value) -> Result<String, String> {
        let question = input["question"].as_str().unwrap_or_default().trim();
        if question.is_empty() {
            return Err("write the question".into());
        }
        let options: Vec<String> = input["options"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .take(4)
            .map(str::to_string)
            .collect();
        let ask = self
            .question
            .as_mut()
            .ok_or("nobody is here to answer; decide yourself")?;
        match ask(question, &options) {
            Some(answer) => Ok(format!("The person answered: {answer}")),
            None => Ok("The person gave no answer; decide yourself and say what you chose.".into()),
        }
    }

    /// `edit_lines` on its own, for callers outside the agent loop.
    pub fn apply_line_edits(&self, input: Value) -> Result<String, String> {
        self.edit_lines(arg(input)?)
    }

    pub async fn run(&mut self, call: &ToolCall) -> ToolOutput {
        let outcome = match call.input.clone() {
            Ok(input) => self.dispatch(&call.name, input).await,
            Err(why) => Err(why),
        };
        let is_error = outcome.is_err();
        ToolOutput {
            id: call.id.clone(),
            content: outcome.unwrap_or_else(|e| e),
            is_error,
        }
    }

    async fn dispatch(&mut self, name: &str, input: Value) -> Result<String, String> {
        match name {
            "find_symbol" => {
                let a: Query = arg(input)?;
                self.index.refresh().map_err(fail)?;
                let found = self.index.find(&a.query, MAX_SYMBOLS).map_err(fail)?;
                Ok(render::symbols(&found, "No symbol matches."))
            }
            "outline" => {
                let a: PathArg = arg(input)?;
                self.index.refresh().map_err(fail)?;
                let found = self.index.outline(&a.path).map_err(fail)?;
                Ok(render::symbols(&found, "No symbols indexed for that path."))
            }
            "callers" => {
                let a: CallersArg = arg(input)?;
                self.index.refresh().map_err(fail)?;
                let depth = a.depth.unwrap_or(1).clamp(1, MAX_DEPTH);
                let found = self.index.callers(&a.name, depth, MAX_HITS).map_err(fail)?;
                let mentions = tl_memory::mentions(&self.root, &a.name, MAX_MENTIONS);
                Ok(render::callers(&a.name, &found) + &render::mentions(&mentions))
            }
            "ask_user" => self.ask_user(input),
            "search" => self.search(arg(input)?),
            "list_files" => self.list(arg(input)?),
            "read_file" => self.read(arg(input)?),
            "edit_lines" => self.edit_lines(arg(input)?),
            "edit_file" => self.edit_file(arg(input)?),
            "write_file" => self.write_file(arg(input)?),
            "run_command" => self.command(arg(input)?).await,
            "try_app" => self.try_app(arg(input)?).await,
            catalog::NAME => {
                let a: MoreArg = arg(input)?;
                self.more_tools(a.name, a.arguments).await
            }
            other => Err(format!("Unknown tool: {other}")),
        }
    }

    /// The absolute path for a path the model gave, if it may be touched.
    fn resolve(&self, path: &str) -> Result<PathBuf, String> {
        let mut full = self.root.clone();
        let relative = Path::new(path);
        let relative = relative.strip_prefix(&self.root).unwrap_or(relative);
        for part in relative.components() {
            match part {
                Component::CurDir => {}
                Component::Normal(name) => full.push(name),
                _ => return Err(format!("{path}: outside the project")),
            }
            // A link could lead anywhere, so none is followed.
            if fs::symlink_metadata(&full).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(format!("{path}: symbolic links are not followed"));
            }
        }
        if off_limits(full.strip_prefix(&self.root).unwrap_or(&full)) {
            return Err(format!("{path}: off limits (version control or secrets)"));
        }
        Ok(full)
    }

    fn relative(&self, full: &Path) -> String {
        let path = full.strip_prefix(&self.root).unwrap_or(full);
        path.to_string_lossy().replace('\\', "/")
    }

    fn load(&self, path: &str) -> Result<(PathBuf, String), String> {
        let full = self.resolve(path)?;
        let meta = fs::metadata(&full).map_err(|e| format!("{path}: {e}"))?;
        if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
            return Err(format!("{path}: not a file under {MAX_FILE_BYTES} bytes"));
        }
        let content = fs::read_to_string(&full).map_err(|e| format!("{path}: {e}"))?;
        Ok((full, content))
    }

    fn files(&self, under: &Path) -> impl Iterator<Item = PathBuf> {
        let root = self.root.clone();
        WalkBuilder::new(under)
            .hidden(false)
            .require_git(false)
            .sort_by_file_path(Path::cmp)
            .filter_entry(move |e| {
                let relative = e.path().strip_prefix(&root).unwrap_or(e.path());
                let name = e.file_name().to_str().unwrap_or("");
                !off_limits(relative) && !matches!(name, "node_modules" | "target" | "vendor")
            })
            .build()
            .flatten()
            .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
            .map(|e| e.into_path())
    }

    fn search(&self, a: SearchArg) -> Result<String, String> {
        let pattern = regex::Regex::new(&a.pattern).map_err(fail)?;
        let under = self.resolve(a.path.as_deref().unwrap_or("."))?;
        let mut out = String::new();
        let mut hits = 0;
        for file in self.files(&under) {
            if fs::metadata(&file).map_or(true, |m| m.len() > MAX_FILE_BYTES) {
                continue;
            }
            let Ok(content) = fs::read_to_string(&file) else {
                continue;
            };
            for (i, line) in content.lines().enumerate() {
                if !pattern.is_match(line) {
                    continue;
                }
                if hits == MAX_HITS {
                    out.push_str("More matches exist; narrow the pattern.\n");
                    return Ok(out);
                }
                hits += 1;
                let _ = writeln!(
                    out,
                    "{}:{}: {}",
                    self.relative(&file),
                    i + 1,
                    clip(line.trim())
                );
            }
        }
        if out.is_empty() {
            out.push_str("No match.");
        }
        Ok(out)
    }

    fn list(&self, a: ListArg) -> Result<String, String> {
        let under = self.resolve(a.path.as_deref().unwrap_or("."))?;
        let mut names: Vec<String> = self
            .files(&under)
            .take(MAX_LIST + 1)
            .map(|f| self.relative(&f))
            .collect();
        if names.len() > MAX_LIST {
            names.truncate(MAX_LIST);
            names.push("More files exist; list a folder.".into());
        }
        if names.is_empty() {
            return Ok("No files.".into());
        }
        Ok(names.join("\n"))
    }

    fn read(&self, a: ReadArg) -> Result<String, String> {
        let (_, content) = self.load(&a.path)?;
        let start = a.start.unwrap_or(1).max(1);
        let end = a
            .end
            .unwrap_or(usize::MAX)
            .min(start.saturating_add(MAX_READ_LINES - 1));
        let total = content.lines().count();
        let mut out = String::new();
        for (i, line) in content.lines().enumerate().take(end).skip(start - 1) {
            let _ = writeln!(out, "{}\t{}", i + 1, clip(line));
        }
        if end < total && a.end.is_none_or(|asked| asked > end) {
            let _ = writeln!(out, "({total} lines; continue with start={})", end + 1);
        }
        if out.is_empty() {
            let _ = writeln!(out, "({total} lines; nothing in that range)");
        }
        Ok(out)
    }

    fn edit_lines(&self, a: LineEdits) -> Result<String, String> {
        if a.edits.is_empty() {
            return Err("No edits given.".into());
        }
        // Each file is loaded once, keyed by its resolved path.
        let mut files: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
        let mut problems = String::new();
        for edit in &a.edits {
            let full = self.resolve(&edit.path)?;
            if !files.contains_key(&full) {
                let (_, content) = self.load(&edit.path)?;
                // Line endings stay attached, so they survive the edit.
                let lines = content.split_inclusive('\n').map(str::to_string).collect();
                files.insert(full.clone(), lines);
            }
            let lines = files.get_mut(&full).expect("just inserted");
            let at = format!("{}:{}", edit.path, edit.line);
            let Some(line) = edit.line.checked_sub(1).and_then(|i| lines.get_mut(i)) else {
                let _ = writeln!(problems, "{at}: no such line");
                continue;
            };
            match (edit.old.is_empty(), line.matches(&edit.old).count()) {
                (false, 1) => *line = line.replacen(&edit.old, &edit.new, 1),
                (true, _) => {
                    let _ = writeln!(problems, "{at}: `old` is empty");
                }
                (_, n) => {
                    let _ = writeln!(
                        problems,
                        "{at}: `old` occurs {n} times in: {}",
                        clip(line.trim())
                    );
                }
            }
        }
        if !problems.is_empty() {
            return Err(format!("Nothing was changed.\n{problems}"));
        }
        // A new line inside `new` shifts later lines of the same file, so lines
        // were edited by their original numbers and are joined only now.
        for (path, lines) in &files {
            fs::write(path, lines.concat()).map_err(|e| format!("{}: {e}", self.relative(path)))?;
        }
        // The new lines are shown, so there is no need to read them again.
        let mut out = format!(
            "Changed {} lines in {} files:\n",
            a.edits.len(),
            files.len()
        );
        let mut shown = std::collections::BTreeSet::new();
        for edit in &a.edits {
            let lines = &files[&self.resolve(&edit.path)?];
            if shown.len() < MAX_HITS && shown.insert((&edit.path, edit.line)) {
                let line = clip(lines[edit.line - 1].trim());
                let _ = writeln!(out, "{}:{}: {line}", edit.path, edit.line);
            }
        }
        Ok(out)
    }

    fn edit_file(&self, a: FileEdit) -> Result<String, String> {
        let (full, content) = self.load(&a.path)?;
        let count = if a.old.is_empty() {
            0
        } else {
            content.matches(&a.old).count()
        };
        if count != 1 {
            return Err(format!(
                "`old` occurs {count} times in {}; it must occur once.",
                a.path
            ));
        }
        fs::write(&full, content.replacen(&a.old, &a.new, 1)).map_err(fail)?;
        Ok(format!("Changed {}.", a.path))
    }

    fn write_file(&self, a: FileContent) -> Result<String, String> {
        let full = self.resolve(&a.path)?;
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).map_err(fail)?;
        }
        fs::write(&full, &a.content).map_err(|e| format!("{}: {e}", a.path))?;
        Ok(format!("Wrote {} ({} bytes).", a.path, a.content.len()))
    }

    async fn command(&mut self, a: CommandArg) -> Result<String, String> {
        let root = self.root.clone();
        let confined = if self.sandboxed && !a.network {
            Some(false)
        } else {
            let shown = match a.network {
                true => format!("{} (with network)", a.command),
                false => a.command.clone(),
            };
            if !(self.approve)(&described(&shown, &a.command, &root)) {
                return Err("The person did not allow this command.".into());
            }
            self.sandboxed.then_some(a.network)
        };
        Ok(self.execute(&a.command, &root, confined).await?.text)
    }

    /// Runs a shell command. `confined` is `Some(network)` for the sandbox.
    async fn execute(
        &self,
        line: &str,
        folder: &Path,
        confined: Option<bool>,
    ) -> Result<Ran, String> {
        let (shell, flag) = if cfg!(windows) {
            ("cmd", "/C")
        } else {
            ("sh", "-c")
        };
        let prepare = |command: &mut Command| {
            // Commands have no use for the person's model keys, nor for the
            // sockets that lead to their keychain and SSH keys.
            for (name, _) in std::env::vars_os() {
                let name = name.to_string_lossy().into_owned();
                if is_private_name(&name) {
                    command.env_remove(name);
                }
            }
            command
                .current_dir(plain(folder))
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                // Windows must not run an `npm.cmd` the project brought.
                .env("NoDefaultCurrentDirectoryInExePath", "1");
            #[cfg(unix)]
            command.process_group(0);
            #[cfg(windows)]
            command.creation_flags(NO_WINDOW);
        };
        // Git runs what its settings and hooks say, outside any sandbox.
        let git = confined.is_some().then(|| GitGuard::take(&self.root));
        let mut child = match confined {
            Some(network) => {
                sandbox::spawn(shell, &[flag, line], &self.root, network, prepare).map_err(fail)?
            }
            None => {
                let mut command = Command::new(shell);
                command.args([flag, line]);
                prepare(&mut command);
                command.spawn().map_err(fail)?
            }
        };
        let pid = child.id();
        let mut group = Group(pid);
        let stdout = child.stdout.take().expect("piped");
        let stderr = child.stderr.take().expect("piped");
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let finished = tokio::time::timeout(COMMAND_TIMEOUT, async {
            tokio::join!(tail(stdout, &mut out), tail(stderr, &mut err), child.wait()).2
        })
        .await;
        let (success, status) = match finished {
            Ok(status) => {
                let status = status.map_err(fail)?;
                (status.success(), status.to_string())
            }
            Err(_) => {
                kill_tree(pid).await;
                let _ = child.kill().await;
                let seconds = COMMAND_TIMEOUT.as_secs();
                (false, format!("stopped after {seconds} seconds"))
            }
        };
        group.0 = None;
        let mut text = format!(
            "{status}\n{}{}",
            String::from_utf8_lossy(&out),
            String::from_utf8_lossy(&err)
        );
        if git.is_some_and(|g| g.restore()) {
            text.push_str(
                "\nChanges this command made to .git/config or git hooks were undone: \
                 they would run outside the sandbox.",
            );
        }
        Ok(Ran { success, text })
    }
}

/// `npm run build` says little; add what the project makes it run, so that a
/// changed script is asked about again.
pub fn described(label: &str, line: &str, folder: &Path) -> String {
    let words: Vec<&str> = line.split_whitespace().collect();
    let script = match words.as_slice() {
        ["npm" | "pnpm" | "yarn" | "bun", "run", name, ..] => name,
        ["npm" | "pnpm" | "yarn", name @ ("test" | "start"), ..] => name,
        _ => return label.to_string(),
    };
    let manifest = fs::read_to_string(folder.join("package.json")).unwrap_or_default();
    let manifest: Value = serde_json::from_str(&manifest).unwrap_or(Value::Null);
    let mut out = label.to_string();
    // npm runs the `pre` and `post` scripts around the one named.
    for name in [
        format!("pre{script}"),
        script.to_string(),
        format!("post{script}"),
    ] {
        if let Some(text) = manifest["scripts"][&name].as_str() {
            out.push_str(&format!("\n  {name}: {text}"));
        }
    }
    out
}

/// Kills the command's whole process group if it is abandoned half way.
struct Group(Option<u32>);

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(pid) = self.0 {
            kill_group(pid);
        }
    }
}

/// A program started from the desktop app must not open a console window of
/// its own on Windows.
pub const NO_WINDOW: u32 = 0x0800_0000;

/// Ends a process and everything it started.
pub fn kill_group(pid: u32) {
    let mut kill = if cfg!(windows) {
        let mut c = std::process::Command::new("taskkill");
        c.args(["/T", "/F", "/PID", &pid.to_string()]);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, NO_WINDOW);
        c
    } else {
        let mut c = std::process::Command::new("kill");
        c.args(["-KILL", "--", &format!("-{pid}")]);
        c
    };
    let _ = kill.stdout(Stdio::null()).stderr(Stdio::null()).status();
}

struct Ran {
    success: bool,
    text: String,
}

/// Keeps only the end of a stream, where errors and summaries are.
async fn tail(mut from: impl AsyncRead + Unpin, into: &mut Vec<u8>) {
    let mut chunk = [0; 4096];
    while let Ok(n @ 1..) = from.read(&mut chunk).await {
        into.extend_from_slice(&chunk[..n]);
        if into.len() > MAX_COMMAND_OUTPUT {
            into.drain(..into.len() - MAX_COMMAND_OUTPUT);
        }
    }
}

/// Stops the processes a timed-out command started, not only the shell.
async fn kill_tree(pid: Option<u32>) {
    let Some(pid) = pid else { return };
    let mut kill = if cfg!(windows) {
        let mut c = Command::new("taskkill");
        c.args(["/T", "/F", "/PID", &pid.to_string()]);
        #[cfg(windows)]
        c.creation_flags(NO_WINDOW);
        c
    } else {
        let mut c = Command::new("kill");
        c.args(["-KILL", "--", &format!("-{pid}")]);
        c
    };
    let _ = kill
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
}

/// A path as other programs take it: Windows' canonical form starts with
/// `\\?\`, and `cmd` refuses to work in such a folder.
pub fn plain(path: &Path) -> PathBuf {
    match path.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with("UNC") => rest.into(),
        _ => path.into(),
    }
}

/// Environment variables a command run for the agent does not get.
pub fn is_private_name(name: &str) -> bool {
    matches!(
        name,
        "SSH_AUTH_SOCK" | "DBUS_SESSION_BUS_ADDRESS" | "XDG_RUNTIME_DIR"
    ) || is_secret_name(name)
        // Git's settings passed this way go together: without the keys, which
        // look like secrets, the count left behind breaks every git command.
        || name == "GIT_CONFIG_COUNT"
        || name.starts_with("GIT_CONFIG_VALUE_")
}

fn is_secret_name(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "CREDENTIAL"]
        .iter()
        .any(|word| name.contains(word))
}

/// Version control data, this tool's own state, and files that usually hold secrets.
pub fn off_limits(relative: &Path) -> bool {
    relative.components().any(|part| {
        let name = part.as_os_str().to_string_lossy().to_ascii_lowercase();
        // Windows opens `.git.`, `.env::$DATA` and `GIT~1` as the real ones.
        if cfg!(windows)
            && name
                .split('~')
                .skip(1)
                .any(|r| r.starts_with(|c: char| c.is_ascii_digit()))
        {
            return true;
        }
        let name = name
            .split(':')
            .next()
            .unwrap_or_default()
            .trim_end_matches(['.', ' ']);
        matches!(
            name,
            ".git" | ".tlstudio" | ".env" | ".npmrc" | ".netrc" | "id_rsa" | "id_ed25519"
        ) || (name.starts_with(".env.") && !name.ends_with("example"))
            || name.ends_with(".pem")
            || name.ends_with(".key")
    })
}

fn clip(line: &str) -> std::borrow::Cow<'_, str> {
    match line.char_indices().nth(MAX_LINE_CHARS) {
        Some((cut, _)) => format!("{}…", &line[..cut]).into(),
        None => line.into(),
    }
}
