//! Tools that are not sent to the model with every request: it asks for the
//! list, then for the one it needs. The list of tools the model is given never
//! changes, so the provider's cache stays good.

use crate::mcp::{Client, Server};
use crate::templates;
use crate::tools::Toolbox;
use serde_json::{Value, json};
use std::collections::HashMap;
use tl_memory::render;

pub const NAME: &str = "more_tools";

/// Outside servers offered unless the person's own list says otherwise.
pub fn default_servers() -> Vec<Server> {
    serde_json::from_str(include_str!("catalog.json")).expect("the built-in catalog is valid")
}

#[derive(Default)]
pub(crate) struct Catalog {
    pub servers: Vec<Server>,
    pub running: HashMap<String, Client>,
}

struct Builtin {
    name: &'static str,
    description: &'static str,
    parameters: Value,
}

fn builtins() -> Vec<Builtin> {
    vec![
        Builtin {
            name: "check_page",
            description: "Open the web app in a browser and list errors, accessibility and \
                          safety problems.",
            parameters: json!({}),
        },
        Builtin {
            name: "find_problems",
            description: "Contradictions across the project: imports of nothing, missing \
                          elements, requests no route answers, unknown tables and columns.",
            parameters: json!({}),
        },
        Builtin {
            name: "dependencies",
            description: "What a file imports and which files import it.",
            parameters: json!({"path": "file, relative to the project"}),
        },
        Builtin {
            name: "diagnostics",
            description: "Type and syntax errors in one file, as an editor shows them \
                          (JavaScript, TypeScript, Python, Go).",
            parameters: json!({"path": "file, relative to the project"}),
        },
        Builtin {
            name: "new_from_template",
            description: "In an empty project, start a web app from a safe template.",
            parameters: json!({"template": templates::ABOUT, "language": "fa or en"}),
        },
    ]
}

impl Toolbox {
    /// The `more_tools` tool: without a name, what there is; with a name only,
    /// how to use it; with arguments, runs it.
    pub(crate) async fn more_tools(
        &mut self,
        name: Option<String>,
        arguments: Option<Value>,
    ) -> Result<String, String> {
        let Some(name) = name else {
            let mut list: Vec<String> = builtins()
                .iter()
                .map(|b| format!("{}: {}", b.name, b.description))
                .collect();
            list.extend(
                self.catalog
                    .servers
                    .iter()
                    .map(|s| format!("{} (tool server): {}", s.name, s.description)),
            );
            return Ok(list.join("\n"));
        };
        if let Some(b) = builtins().into_iter().find(|b| b.name == name) {
            let Some(arguments) = arguments else {
                return Ok(format!("{}\narguments: {}", b.description, b.parameters));
            };
            return self.builtin(b.name, arguments).await;
        }
        let (server, tool) = match name.split_once('.') {
            Some((server, tool)) => (server, Some(tool)),
            None => (name.as_str(), None),
        };
        let server = self
            .catalog
            .servers
            .iter()
            .find(|s| s.name == server)
            .cloned()
            .ok_or_else(|| format!("no tool {name:?}; call more_tools with no name to list"))?;
        if !self.catalog.running.contains_key(&server.name) {
            // It runs outside the sandbox and may download itself.
            let line = format!(
                "start tool server: {} {} (with network)",
                server.command,
                server.args.join(" ")
            );
            if !self.ask(&line) {
                return Err("The person did not allow this tool server.".into());
            }
            let client = Client::start(&server, self.root()).await?;
            self.catalog.running.insert(server.name.clone(), client);
        }
        let client = self
            .catalog
            .running
            .get_mut(&server.name)
            .ok_or("the tool server is not running")?;
        let Some(tool) = tool else {
            let tools = client.tools().await?;
            let lines: Vec<String> = tools
                .iter()
                .map(|t| {
                    let about = t["description"].as_str().unwrap_or_default();
                    let about = about.split(['.', '\n']).next().unwrap_or_default();
                    format!(
                        "{}.{}: {about}",
                        server.name,
                        t["name"].as_str().unwrap_or("?")
                    )
                })
                .collect();
            return Ok(lines.join("\n"));
        };
        match arguments {
            Some(arguments) => client.call(tool, arguments).await,
            None => client
                .tools()
                .await?
                .iter()
                .find(|t| t["name"] == tool)
                .map(|t| format!("{}\narguments: {}", t["description"], t["inputSchema"]))
                .ok_or_else(|| format!("{} has no tool {tool:?}", server.name)),
        }
    }

    async fn builtin(&mut self, name: &str, arguments: Value) -> Result<String, String> {
        let text = |key: &str| arguments[key].as_str().unwrap_or_default().to_string();
        match name {
            "check_page" => match self.audit().await {
                Some(checked) => Ok(checked.output),
                None => Err("This project has no page that can be opened as it is.".into()),
            },
            "find_problems" => Ok(render::problems(&tl_memory::problems(self.root()))),
            "dependencies" => {
                let path = text("path").replace('\\', "/");
                Ok(render::dependencies(&tl_memory::dependencies(
                    self.root(),
                    path.trim_start_matches("./"),
                )))
            }
            "diagnostics" => self.diagnostics(&text("path")).await,
            "new_from_template" => {
                templates::create(self.root(), &text("template"), &text("language"))
            }
            _ => Err(format!("no tool {name:?}")),
        }
    }
}
