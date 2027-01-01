//! The language server client, against a stand-in server.

use std::fs;
use tl_agent::lsp;

/// Asks for configuration, then reports twice, as real servers do.
const SERVER: &str = r#"
let buffer = Buffer.alloc(0);
const send = (m) => {
  const body = JSON.stringify(m);
  process.stdout.write(`Content-Length: ${Buffer.byteLength(body)}\r\n\r\n${body}`);
};
const report = (uri, diagnostics) =>
  send({ jsonrpc: "2.0", method: "textDocument/publishDiagnostics", params: { uri, diagnostics } });
const at = (line) => ({ start: { line, character: 4 }, end: { line, character: 5 } });
process.stdin.on("data", (data) => {
  buffer = Buffer.concat([buffer, data]);
  for (;;) {
    const head = buffer.indexOf("\r\n\r\n");
    if (head < 0) return;
    const length = Number(/Content-Length: (\d+)/.exec(buffer.subarray(0, head).toString())[1]);
    if (buffer.length < head + 4 + length) return;
    const message = JSON.parse(buffer.subarray(head + 4, head + 4 + length));
    buffer = buffer.subarray(head + 4 + length);
    if (message.method === "initialize") send({ jsonrpc: "2.0", id: message.id, result: {} });
    if (message.method === "textDocument/didOpen") {
      send({ jsonrpc: "2.0", id: "c", method: "workspace/configuration", params: { items: [{}] } });
      const uri = message.params.textDocument.uri;
      report(uri, []);
      setTimeout(() => report(uri, [
        { range: at(1), severity: 1, message: "no such name" },
        { range: at(2), severity: 4, message: "only a hint" },
      ]), 200);
    }
  }
});
"#;

#[tokio::test]
async fn the_last_report_wins_and_hints_are_left_out() {
    let Some(node) = lsp::installed("node") else {
        assert!(std::env::var_os("CI").is_none(), "node is needed in CI");
        return;
    };
    let dir = std::env::temp_dir().join(format!("tl lsp-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("server.js"), SERVER).unwrap();
    fs::write(dir.join("a.ts"), "const a = 1;\nb;\n").unwrap();
    let dir = fs::canonicalize(&dir).unwrap();
    let text = lsp::diagnostics(&node, &["server.js"], "typescript", &dir, "a.ts", false)
        .await
        .unwrap();
    assert_eq!(text, "a.ts:2:5: error: no such name");
    let _ = fs::remove_dir_all(&dir);
}
