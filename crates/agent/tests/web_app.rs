//! The browser check against pages with planted faults and against the
//! templates, and the tool catalog. Runs with whatever Chrome or Edge is here;
//! with TL_REQUIRE_BROWSER set (as in CI), having none is a failure.

use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use tl_agent::mcp::Server;
use tl_agent::tools::Toolbox;
use tl_agent::{ToolCall, audit, site, templates};

struct Project(PathBuf);

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("tl-app-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for (file, content) in files {
            fs::write(dir.join(file), content).unwrap();
        }
        Self(dir)
    }

    fn report(&self) -> audit::Report {
        let dir = site::site_root(&self.0).unwrap();
        audit::audit(&self.0, &dir).unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn have_browser() -> bool {
    let found = !audit::browsers().is_empty();
    assert!(
        found || std::env::var_os("TL_REQUIRE_BROWSER").is_none(),
        "no browser to test with"
    );
    found
}

const FAULTY: &str = r##"<!doctype html><html><head></head><body>
<img src="missing.png">
<input name="q"><button></button><a href="#x"></a>
<div id="a"></div><div id="a"></div>
<div style="width: 900px">wide</div>
<p style="color: #bbb; background: #fff">faint</p>
<form><input type="password" aria-label="p"></form>
<script src="app.js"></script>
</body></html>"##;

const FAULTY_SCRIPT: &str = r#"
const key = "sk-ant-api03-abcdefghijklmnopqrstuvwxyz";
eval("1 + 1");
document.body.innerHTML += "<i>" + key + "</i>";
console.error("boom");
const image = "<img src='http://example.invalid/a.png'>";
missingFunction();
"#;

#[test]
fn every_planted_fault_is_found() {
    let project = Project::new(
        "faulty",
        &[("index.html", FAULTY), ("app.js", FAULTY_SCRIPT)],
    );
    let opened = have_browser();
    let report = project.report();
    assert_eq!(report.opened, opened);
    let codes: Vec<&str> = report.findings.iter().map(|f| f.code.as_str()).collect();
    let mut expected = vec!["S1", "S2", "S3", "W3"];
    if opened {
        expected.extend([
            "E1", "E2", "A1", "A2", "A3", "A4", "A5", "A6", "A7", "A8", "S4", "W1", "W4",
        ]);
    }
    for code in expected {
        assert!(codes.contains(&code), "{code} not in {}", report.text());
    }
    assert!(!report.passed());
}

#[test]
fn every_template_passes_in_both_languages() {
    have_browser();
    for name in ["list", "form", "page"] {
        for language in ["fa", "en"] {
            let project = Project::new(&format!("{name}-{language}"), &[]);
            templates::create(&project.0, name, language).unwrap();
            let report = project.report();
            assert_eq!(report.opened, have_browser(), "{}", report.text());
            assert!(
                report.findings.is_empty(),
                "{name} {language}:\n{}",
                report.text()
            );
            let page = fs::read_to_string(project.0.join("index.html")).unwrap();
            assert!(!page.contains("{{"), "{page}");
            // A second template would destroy the first.
            assert!(templates::create(&project.0, name, language).is_err());
        }
    }
}

#[test]
fn a_project_that_needs_building_is_checked_once_built() {
    let project = Project::new("node", &[("package.json", "{}"), ("index.html", "<p>")]);
    assert_eq!(site::site_root(&project.0), None);
    fs::create_dir(project.0.join("dist")).unwrap();
    fs::write(project.0.join("dist/index.html"), "<p>").unwrap();
    assert_eq!(site::site_root(&project.0), Some(project.0.join("dist")));
}

async fn more(tools: &mut Toolbox, input: Value) -> (bool, String) {
    let out = tools
        .run(&ToolCall {
            id: "1".into(),
            name: "more_tools".into(),
            input: Ok(input),
        })
        .await;
    (out.is_error, out.content)
}

/// A tool server small enough to write here, in whatever shell there is.
const SERVER: &str = r#"
const lines = require("readline").createInterface({ input: process.stdin });
const say = (id, result) => console.log(JSON.stringify({ jsonrpc: "2.0", id, result }));
lines.on("line", (line) => {
  const m = JSON.parse(line);
  if (m.method === "initialize") say(m.id, { protocolVersion: "2025-06-18", capabilities: {} });
  if (m.method === "tools/list")
    say(m.id, { tools: [{ name: "shout", description: "Says it loudly.", inputSchema: { type: "object" } }] });
  if (m.method === "tools/call")
    say(m.id, { content: [{ type: "text", text: m.params.arguments.word.toUpperCase() }] });
});
"#;

#[tokio::test]
async fn the_catalog_lists_describes_and_runs() {
    let project = Project::new("catalog", &[("server.js", SERVER)]);
    let allow = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let allowed = allow.clone();
    let mut tools = Toolbox::open(
        &project.0,
        Box::new(move |_| allowed.load(std::sync::atomic::Ordering::Relaxed)),
    )
    .unwrap();
    tools.set_servers(vec![Server {
        env: Default::default(),
        name: "loud".into(),
        description: "Shouts.".into(),
        command: "node".into(),
        args: vec!["server.js".into()],
    }]);

    let (_, list) = more(&mut tools, json!({})).await;
    assert!(
        list.contains("check_page") && list.contains("loud (tool server)"),
        "{list}"
    );
    let (error, how) = more(&mut tools, json!({"name": "new_from_template"})).await;
    assert!(!error && how.contains("language"), "{how}");

    // An outside server starts only if the person agrees.
    let (error, refused) = more(&mut tools, json!({"name": "loud"})).await;
    assert!(error && refused.contains("did not allow"), "{refused}");
    allow.store(true, std::sync::atomic::Ordering::Relaxed);
    let (error, offered) = more(&mut tools, json!({"name": "loud"})).await;
    assert!(
        !error && offered.contains("loud.shout: Says it loudly"),
        "{offered}"
    );
    let call = json!({"name": "loud.shout", "arguments": {"word": "hi"}});
    assert_eq!(more(&mut tools, call).await, (false, "HI".to_string()));

    let made = json!({"name": "new_from_template",
                      "arguments": {"template": "page", "language": "en"}});
    let (error, text) = more(&mut tools, made).await;
    assert!(!error, "{text}");
    assert!(project.0.join("index.html").is_file());
}

#[test]
fn publishing_leaves_out_hidden_files_and_refuses_secrets() {
    let project = Project::new(
        "publish",
        &[
            ("index.html", "<p>hi</p>"),
            (".env", "TOKEN=x"),
            ("server.key", "k"),
        ],
    );
    let zip = tl_agent::publish::package(&project.0).unwrap();
    let text = String::from_utf8_lossy(&zip);
    assert!(text.contains("index.html"));
    assert!(
        !text.contains(".env") && !text.contains("server.key"),
        "{text}"
    );

    let key = "sk-ant-api03-abcdefghijklmnopqrstuvwxyz";
    fs::write(project.0.join("app.js"), format!("const k = '{key}';")).unwrap();
    let refused = tl_agent::publish::package(&project.0).unwrap_err();
    assert!(refused.contains("app.js:1"), "{refused}");
}

#[test]
fn a_trial_presses_the_apps_own_buttons() {
    have_browser();
    if audit::browsers().is_empty() {
        return;
    }
    let project = Project::new(
        "trial",
        &[(
            "index.html",
            r#"<!doctype html><html lang="en"><title>t</title>
<label>New task <input id="task"></label><button id="add">Add</button><ul></ul>
<script>
const list = document.querySelector("ul");
const show = (t) => list.append(Object.assign(document.createElement("li"), { textContent: t }));
(JSON.parse(localStorage.tasks || "[]")).forEach(show);
add.onclick = () => {
  if (!confirm("sure?")) return;
  show(task.value);
  localStorage.tasks = JSON.stringify([...list.children].map((li) => li.textContent));
};
</script>"#,
        )],
    );
    let step = |action: &str, target: &str, value: &str| audit::Step {
        action: action.into(),
        target: target.into(),
        value: value.into(),
    };
    let mut steps = vec![
        step("type", "New task", "buy milk"),
        step("click", "Add", ""),
        step("reload", "", ""),
        step("expect", "ul", "buy milk"),
    ];
    let (passed, report) = audit::try_app(&project.0, &steps).unwrap();
    assert!(passed, "{report}");
    steps.push(step("expect", "", "never written"));
    let (passed, report) = audit::try_app(&project.0, &steps).unwrap();
    assert!(!passed && report.contains("✗ see"), "{report}");
    // Nothing is proven by clicking alone.
    assert!(audit::try_app(&project.0, &steps[..2]).is_err());
}
