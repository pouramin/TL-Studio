//! Looks at a web app the way a person's browser will, against the list in
//! docs/WEB_CHECKLIST.md: its files are read, and the page is opened in the
//! Chrome or Edge already on this computer.

use crate::site;
use ignore::WalkBuilder;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

const LOAD_LIMIT: Duration = Duration::from_secs(20);
/// How long the page must be quiet after loading.
const QUIET: Duration = Duration::from_millis(800);
const MAX_PER_CODE: usize = 5;
const MAX_SCANNED: u64 = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// From the checklist: `E1`, `A5`, …
    pub code: String,
    pub detail: String,
}

impl Finding {
    fn new(code: &str, detail: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            detail: detail.into(),
        }
    }

    pub fn required(&self) -> bool {
        !self.code.starts_with('W')
    }

    fn meaning(&self) -> &'static str {
        match self.code.as_str() {
            "E1" => "JavaScript error while the page loads",
            "E2" => "a file of the app did not load",
            "A1" => "set <html lang>",
            "A2" => "give the page a <title>",
            "A3" => "add <meta name=viewport content=\"width=device-width, initial-scale=1\">",
            "A4" => "image without alt",
            "A5" => "form field without a <label> or aria-label",
            "A6" => "button or link without a name",
            "A7" => "scrolls sideways on a phone",
            "A8" => "id used twice",
            "S1" => "a secret in a file the browser gets; remove it",
            "S2" => "runs text as code (eval, new Function, document.write)",
            "S3" => "loads over insecure http://",
            "S4" => "password sent in the address (GET form)",
            "W1" => "text hard to read against its background",
            "W2" => "outside script without integrity",
            "W3" => "innerHTML with a variable: use textContent for data",
            "W4" => "no main heading",
            _ => "",
        }
    }
}

pub struct Report {
    pub findings: Vec<Finding>,
    /// False when no browser would open it, so only the files were read.
    pub opened: bool,
}

impl Report {
    pub fn passed(&self) -> bool {
        !self.findings.iter().any(Finding::required)
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        for f in &self.findings {
            let kind = if f.required() { "must fix" } else { "warning" };
            out.push_str(&format!(
                "{} ({kind}): {} [{}]\n",
                f.code,
                f.meaning(),
                f.detail
            ));
        }
        if !self.opened {
            out.push_str(
                "No Chrome or Edge could be started, so the page was not opened: only files were read.\n",
            );
        }
        if out.is_empty() {
            out.push_str("Nothing found.\n");
        }
        out
    }
}

/// The files a browser would be given, with their text.
fn scripts_and_pages(dir: &Path) -> impl Iterator<Item = (String, String)> {
    let root = dir.to_path_buf();
    WalkBuilder::new(dir)
        .require_git(false)
        .filter_entry(|e| e.file_name() != "node_modules")
        .build()
        .flatten()
        .filter_map(move |e| {
            let relative = e.path().strip_prefix(&root).ok()?;
            let name = relative.to_string_lossy().replace('\\', "/");
            let kind = name.rsplit('.').next()?;
            let text = matches!(kind, "html" | "htm" | "js" | "mjs" | "css" | "json")
                && e.metadata().is_ok_and(|m| m.len() <= MAX_SCANNED)
                && site::file_for(&root, &name).is_some();
            text.then(|| std::fs::read_to_string(e.path()).ok())
                .flatten()
                .map(|content| (name, content))
        })
}

const SECRET: &str = r"sk-ant-[A-Za-z0-9_-]{20,}|sk-or-v1-[A-Za-z0-9]{32,}|sk-(proj-)?[A-Za-z0-9]{32,}|AIza[0-9A-Za-z_-]{35}|gh[pousr]_[A-Za-z0-9]{36}|AKIA[0-9A-Z]{16}|sk_live_[A-Za-z0-9]{20,}|-----BEGIN [A-Z ]*PRIVATE KEY";

/// The first line of `text` that holds what looks like a secret key.
pub(crate) fn secret_line(text: &str) -> Option<usize> {
    let found = Regex::new(SECRET).expect("a fixed pattern").find(text)?;
    Some(text[..found.start()].matches('\n').count() + 1)
}

/// What can be told from the files alone. `built` files are a tool's output,
/// where only secrets and addresses are the author's doing.
pub fn scan(dir: &Path, built: bool) -> Vec<Finding> {
    let pattern = |p: &str| Regex::new(p).expect("a fixed pattern");
    let secret = pattern(SECRET);
    let runs_text = pattern(r"\beval\s*\(|\bnew\s+Function\s*\(|\bdocument\.write\s*\(");
    let inner =
        pattern(r#"\.(inner|outer)HTML\s*\+?=\s*([^'"`\s;]|`[^`]*\$\{|['"][^'"]*['"]\s*\+)"#);
    let insecure = pattern(
        r#"<(script|img|iframe|source|video|audio)\b[^>]*\ssrc\s*=\s*["']http://|<link\b[^>]*\shref\s*=\s*["']http://|url\(\s*["']?http://"#,
    );
    let local = pattern(r#"http://(localhost|127\.0\.0\.1)"#);
    let mut found = Vec::new();
    for (name, content) in scripts_and_pages(dir) {
        let library = built || name.ends_with(".min.js");
        for (number, line) in content.lines().enumerate() {
            let place = || format!("{name}:{}", number + 1);
            if secret.is_match(line) {
                found.push(Finding::new("S1", place()));
            }
            if !library && runs_text.is_match(line) {
                found.push(Finding::new("S2", place()));
            }
            if !library && inner.is_match(line) {
                found.push(Finding::new("W3", place()));
            }
            if insecure.is_match(line) && !local.is_match(line) {
                found.push(Finding::new("S3", place()));
            }
        }
    }
    found
}

/// Where the person's Chrome or Edge is, best first. `TL_BROWSER` names one,
/// or, naming no file, turns the browser off.
pub fn browsers() -> Vec<PathBuf> {
    if let Some(chosen) = std::env::var_os("TL_BROWSER") {
        let chosen = PathBuf::from(chosen);
        return Vec::from_iter(chosen.is_file().then_some(chosen));
    }
    let mut places: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        for base in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(base) {
                let base = PathBuf::from(base);
                places.push(base.join(r"Google\Chrome\Application\chrome.exe"));
                places.push(base.join(r"Microsoft\Edge\Application\msedge.exe"));
            }
        }
    } else if cfg!(target_os = "macos") {
        for app in ["Google Chrome", "Microsoft Edge", "Chromium"] {
            places.push(format!("/Applications/{app}.app/Contents/MacOS/{app}").into());
        }
    } else if let Some(path) = std::env::var_os("PATH") {
        for name in [
            "google-chrome",
            "google-chrome-stable",
            "microsoft-edge",
            "chromium",
            "chromium-browser",
        ] {
            places.extend(std::env::split_paths(&path).map(|dir| dir.join(name)));
        }
    }
    places.retain(|p| p.is_file());
    places
}

fn is_root() -> bool {
    std::fs::read_to_string("/proc/self/status").is_ok_and(|s| {
        s.lines()
            .any(|l| l.starts_with("Uid:") && l.split_whitespace().nth(2) == Some("0"))
    })
}

/// A headless browser with a profile of its own, removed when done.
struct Browser {
    child: Child,
    profile: PathBuf,
    socket: WebSocket<TcpStream>,
    next: u64,
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.send(None, "Browser.close", json!({}));
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until && matches!(self.child.try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.profile);
    }
}

impl Browser {
    fn start(program: &Path) -> Result<Self, String> {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let profile =
            std::env::temp_dir().join(format!("tl-browser-{}-{count}", std::process::id()));
        let _ = std::fs::remove_dir_all(&profile);
        std::fs::create_dir_all(&profile).map_err(|e| e.to_string())?;
        let mut command = Command::new(program);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(
            &mut command,
            crate::tools::NO_WINDOW,
        );
        command
            .args([
                "--headless=new",
                "--remote-debugging-port=0",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-extensions",
                "--disable-gpu",
                "--disable-background-networking",
                "--disable-component-update",
                "--disable-sync",
                "--no-pings",
                "--mute-audio",
            ])
            .arg(format!("--user-data-dir={}", profile.display()))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // Chrome refuses to run its own sandbox as root.
        if is_root() {
            command.arg("--no-sandbox");
        }
        let mut child = command
            .arg("about:blank")
            .spawn()
            .map_err(|e| e.to_string())?;

        let started = Instant::now();
        let port_file = profile.join("DevToolsActivePort");
        let connect = || -> Option<WebSocket<TcpStream>> {
            let text = std::fs::read_to_string(&port_file).ok()?;
            let (port, path) = text.split_once('\n')?;
            let stream = TcpStream::connect(("127.0.0.1", port.parse().ok()?)).ok()?;
            stream
                .set_read_timeout(Some(Duration::from_millis(100)))
                .ok()?;
            let url = format!("ws://127.0.0.1:{port}{}", path.trim());
            tungstenite::client(url, stream)
                .ok()
                .map(|(socket, _)| socket)
        };
        loop {
            if let Some(socket) = connect() {
                return Ok(Self {
                    child,
                    profile,
                    socket,
                    next: 0,
                });
            }
            let died = !matches!(child.try_wait(), Ok(None));
            if died || started.elapsed() > LOAD_LIMIT {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(&profile);
                return Err("the browser did not start".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn send(&mut self, session: Option<&str>, method: &str, params: Value) -> Result<u64, String> {
        self.next += 1;
        let mut message = json!({"id": self.next, "method": method, "params": params});
        if let Some(session) = session {
            message["sessionId"] = session.into();
        }
        self.socket
            .send(Message::text(message.to_string()))
            .map_err(|e| format!("browser: {e}"))?;
        Ok(self.next)
    }

    /// The next message, or `None` if none came for a moment.
    fn read(&mut self) -> Result<Option<Value>, String> {
        match self.socket.read() {
            Ok(Message::Text(text)) => Ok(serde_json::from_str(&text).ok()),
            Ok(_) => Ok(None),
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                Ok(None)
            }
            Err(e) => Err(format!("browser: {e}")),
        }
    }

    /// Sends and waits for the answer, handing events to `event`.
    fn call(
        &mut self,
        session: Option<&str>,
        method: &str,
        params: Value,
        event: &mut dyn FnMut(&Value),
    ) -> Result<Value, String> {
        let id = self.send(session, method, params)?;
        let started = Instant::now();
        while started.elapsed() < LOAD_LIMIT {
            let Some(mut message) = self.read()? else {
                continue;
            };
            if message["id"] == id {
                if let Some(error) = message.get("error") {
                    return Err(format!("browser: {method}: {error}"));
                }
                return Ok(message["result"].take());
            }
            event(&message);
        }
        Err(format!("browser: {method} did not answer"))
    }
}

/// An error the page reported, as one line.
fn problem(message: &Value, origin: &str) -> Option<Finding> {
    let p = &message["params"];
    let short = |v: &Value| -> String {
        let text = v.as_str().unwrap_or_default();
        text.lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(200)
            .collect()
    };
    let at = |url: &Value| short(url).trim_start_matches(origin).to_string();
    match message["method"].as_str()? {
        "Runtime.exceptionThrown" => {
            let d = &p["exceptionDetails"];
            let what = d["exception"]["description"]
                .as_str()
                .map_or_else(|| short(&d["text"]), |s| short(&s.into()));
            Some(Finding::new(
                "E1",
                format!(
                    "{what} at {}:{}",
                    at(&d["url"]),
                    d["lineNumber"].as_u64().unwrap_or(0) + 1
                ),
            ))
        }
        "Runtime.consoleAPICalled" if matches!(p["type"].as_str(), Some("error" | "assert")) => {
            let words: Vec<String> = p["args"]
                .as_array()?
                .iter()
                .map(|a| {
                    let v = if a["value"].is_null() {
                        &a["description"]
                    } else {
                        &a["value"]
                    };
                    v.as_str().map_or_else(|| v.to_string(), str::to_string)
                })
                .collect();
            Some(Finding::new("E1", short(&words.join(" ").into())))
        }
        // Network errors are reported by their request, below.
        "Log.entryAdded" if p["entry"]["level"] == "error" && p["entry"]["source"] != "network" => {
            Some(Finding::new("E1", short(&p["entry"]["text"])))
        }
        "Network.responseReceived" => {
            let response = &p["response"];
            let url = response["url"].as_str()?;
            let status = response["status"].as_u64()?;
            (url.starts_with(origin) && status >= 400)
                .then(|| Finding::new("E2", format!("{status} {}", url.trim_start_matches(origin))))
        }
        _ => None,
    }
}

/// A page opened at the width of a phone, with what went wrong so far.
struct Page {
    browser: Browser,
    session: String,
    url: String,
    found: Vec<Finding>,
}

impl Page {
    /// Reads what the page says until it has been quiet for `quiet`.
    fn settle(&mut self, loading: bool, quiet: Duration) -> Result<bool, String> {
        let mut loaded = !loading;
        let started = Instant::now();
        let mut last = Instant::now();
        while started.elapsed() < LOAD_LIMIT && !(loaded && last.elapsed() > quiet) {
            if let Some(message) = self.browser.read()? {
                // A page that never stops talking still ends at the limit.
                last = Instant::now();
                loaded |= message["method"] == "Page.loadEventFired";
                self.found.extend(problem(&message, &self.url));
            }
        }
        Ok(loaded)
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let (found, url) = (&mut self.found, &self.url);
        self.browser
            .call(Some(&self.session), method, params, &mut |m| {
                found.extend(problem(m, url));
            })
    }

    fn evaluate(&mut self, expression: &str) -> Result<String, String> {
        let result = self.call(
            "Runtime.evaluate",
            json!({"expression": expression, "returnByValue": true, "timeout": 5000}),
        )?;
        if result["exceptionDetails"].is_object() {
            return Err("the page could not be examined".into());
        }
        Ok(result["result"]["value"]
            .as_str()
            .unwrap_or_default()
            .into())
    }
}

fn load(program: &Path, url: &str) -> Result<Page, String> {
    let mut browser = Browser::start(program)?;
    let ignore = &mut |_: &Value| {};
    let target = browser.call(
        None,
        "Target.createTarget",
        json!({"url": "about:blank"}),
        ignore,
    )?;
    let attached = browser.call(
        None,
        "Target.attachToTarget",
        json!({"targetId": target["targetId"], "flatten": true}),
        ignore,
    )?;
    let session = attached["sessionId"]
        .as_str()
        .ok_or("browser: no session")?
        .to_string();
    let mut page = Page {
        browser,
        session,
        url: url.into(),
        found: Vec::new(),
    };
    for method in [
        "Runtime.enable",
        "Log.enable",
        "Network.enable",
        "Page.enable",
    ] {
        page.call(method, json!({}))?;
    }
    page.call(
        "Emulation.setDeviceMetricsOverride",
        json!({"width": 375, "height": 800, "deviceScaleFactor": 1, "mobile": false}),
    )?;
    // A question in a window of its own would stop everything.
    page.call(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": "window.alert=()=>{};window.confirm=()=>true;window.prompt=()=>''"}),
    )?;
    let mut loaded = false;
    {
        let (found, url) = (&mut page.found, &page.url);
        page.browser.call(
            Some(&page.session),
            "Page.navigate",
            json!({"url": url}),
            &mut |m| {
                loaded |= m["method"] == "Page.loadEventFired";
                found.extend(problem(m, url));
            },
        )?;
    }
    if !page.settle(!loaded, QUIET)? {
        page.found
            .push(Finding::new("E1", "the page did not finish loading"));
    }
    Ok(page)
}

/// Opens `url` and reports what is wrong.
fn open(program: &Path, url: &str) -> Result<Vec<Finding>, String> {
    let mut page = load(program, url)?;
    let value = page.evaluate(include_str!("audit.js"))?;
    let list: Vec<Value> = serde_json::from_str(&value).map_err(|e| format!("browser: {e}"))?;
    let mut found = std::mem::take(&mut page.found);
    found.extend(list.iter().map(|f| {
        Finding::new(
            f["code"].as_str().unwrap_or_default(),
            f["detail"].as_str().unwrap_or_default(),
        )
    }));
    Ok(found)
}

/// One thing to do in the app, or to expect of it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    /// `click`, `type`, `enter`, `reload`, `expect` or `expect_gone`.
    pub action: String,
    /// A CSS selector, or the words on or beside the thing.
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub value: String,
}

pub const MAX_STEPS: usize = 30;

fn describe(step: &Step) -> String {
    let short = |t: &str| t.chars().take(60).collect::<String>();
    let (target, value) = (short(&step.target), short(&step.value));
    match step.action.as_str() {
        "type" => format!("type “{value}” into {target}"),
        "expect" => format!("see “{value}”"),
        "expect_gone" => format!("no longer see “{value}”"),
        "reload" => "reload the page".into(),
        action => format!("{action} {target}"),
    }
}

/// Does the steps in a real browser, stopping at the first that fails. Says
/// how each went, and whether all of them worked without errors in the page.
pub fn try_app(dir: &Path, steps: &[Step]) -> Result<(bool, String), String> {
    if steps.is_empty() || steps.len() > MAX_STEPS {
        return Err(format!("give 1 to {MAX_STEPS} steps"));
    }
    if !steps.iter().any(|s| s.action.starts_with("expect")) {
        return Err("include at least one expect step, or nothing is shown to work".into());
    }
    let url = site::serve(dir.to_path_buf()).map_err(|e| e.to_string())?;
    let mut page = browsers()
        .iter()
        .find_map(|p| load(p, &url).ok())
        .ok_or("no Chrome or Edge could be started, so the app was not tried")?;
    let mut report = String::new();
    let mut passed = true;
    for step in steps {
        let why = if step.action == "reload" {
            page.call("Page.reload", json!({}))?;
            page.settle(true, QUIET)?;
            String::new()
        } else {
            let argument = serde_json::to_string(step).map_err(|e| e.to_string())?;
            let script = format!("({})({argument})", include_str!("try_app.js").trim_end());
            // What is expected may take a moment to appear.
            let mut why = page.evaluate(&script)?;
            let until = Instant::now() + Duration::from_secs(3);
            while !why.is_empty() && step.action.starts_with("expect") && Instant::now() < until {
                page.settle(false, Duration::from_millis(200))?;
                why = page.evaluate(&script)?;
            }
            page.settle(false, Duration::from_millis(150))?;
            why
        };
        if why.is_empty() {
            report.push_str(&format!("✓ {}\n", describe(step)));
        } else {
            report.push_str(&format!("✗ {}: {why}\n", describe(step)));
            passed = false;
            break;
        }
    }
    let errors: Vec<&Finding> = page.found.iter().filter(|f| f.required()).collect();
    for error in errors.iter().take(MAX_PER_CODE) {
        report.push_str(&format!("✗ error in the page: {}\n", error.detail));
        passed = false;
    }
    Ok((passed, report))
}

/// Checks the web app in the folder `dir`, which `site::site_root` gave.
pub fn audit(project: &Path, dir: &Path) -> Result<Report, String> {
    let built = dir != project && project.join("package.json").is_file();
    let mut findings = scan(dir, built);
    let mut opened = false;
    let programs = browsers();
    if !programs.is_empty() {
        let url = site::serve(dir.to_path_buf()).map_err(|e| e.to_string())?;
        // One that will not start is not the app's fault: try the next.
        if let Some(found) = programs.iter().find_map(|p| open(p, &url).ok()) {
            findings.extend(found);
            opened = true;
        }
    }
    // One broken loop must not bury everything else.
    let mut seen = std::collections::HashMap::new();
    findings.retain(|f| {
        let n = seen.entry(f.code.clone()).or_insert(0);
        *n += 1;
        *n <= MAX_PER_CODE
    });
    findings.sort_by_key(|f| !f.required());
    Ok(Report { findings, opened })
}
