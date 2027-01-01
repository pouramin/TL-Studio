//! Shows the project in the browser. It listens on a port of its own, so the
//! pages in the project, which the agent wrote, are a different origin from
//! the controls and cannot use them.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use tiny_http::{Header, Response, Server};
use tl_agent::tools::off_limits;

pub type Root = Arc<Mutex<Option<PathBuf>>>;

pub fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        _ => "text/plain; charset=utf-8",
    }
}

pub fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("plain header")
}

fn decode(url: &str) -> String {
    let bytes = url.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = (bytes[i] == b'%')
            .then(|| url.get(i + 1..i + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The file a URL asks for: inside the project, no links followed, nothing
/// hidden and no secrets.
fn file_for(root: &Path, url: &str) -> Option<PathBuf> {
    let path = decode(url.split(['?', '#']).next()?);
    let mut full = root.to_path_buf();
    for part in Path::new(path.trim_start_matches('/')).components() {
        let Component::Normal(name) = part else {
            return None;
        };
        let text = name.to_str()?;
        // Windows opens "a.key." and "a.key::$DATA" as "a.key".
        if text.starts_with('.') || text.ends_with(['.', ' ']) || text.contains(':') {
            return None;
        }
        full.push(name);
        if fs::symlink_metadata(&full).is_ok_and(|m| m.file_type().is_symlink()) {
            return None;
        }
    }
    if full.is_dir() {
        full.push("index.html");
    }
    let allowed = !off_limits(full.strip_prefix(root).ok()?);
    (allowed && full.is_file()).then_some(full)
}

/// Only requests addressed to this machine by name: another site cannot point
/// its own domain here and read the answers.
pub fn host_is_local(request: &tiny_http::Request, port: u16) -> bool {
    request.headers().iter().any(|h| {
        h.field.equiv("Host")
            && [format!("127.0.0.1:{port}"), format!("localhost:{port}")]
                .iter()
                .any(|ok| h.value.as_str() == ok)
    })
}

/// Serves `root`, whatever it holds at the time, and returns the port.
pub fn start(root: Root) -> Result<u16, String> {
    let server = Server::http("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = server.server_addr().to_ip().ok_or("no port")?.port();
    std::thread::spawn(move || {
        for request in server.incoming_requests() {
            if !host_is_local(&request, port) {
                let _ = request.respond(Response::empty(403));
                continue;
            }
            let project = root.lock().expect("not poisoned").clone();
            let found = project.and_then(|root| file_for(&root, request.url()));
            let content = found.and_then(|path| {
                let kind = content_type(path.to_str()?);
                Some((fs::read(&path).ok()?, kind))
            });
            let _ = match content {
                Some((bytes, kind)) => request.respond(
                    Response::from_data(bytes)
                        .with_header(header("Content-Type", kind))
                        .with_header(header("Cache-Control", "no-store"))
                        .with_header(header("Cross-Origin-Resource-Policy", "same-origin")),
                ),
                None => request
                    .respond(Response::from_string("Nothing here yet.").with_status_code(404)),
            };
        }
    });
    Ok(port)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_files_of_the_project_are_served() {
        let dir = std::env::temp_dir().join(format!("tl-preview-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        for file in ["index.html", "sub/a b.js", ".env", "server.key"] {
            fs::write(dir.join(file), "x").unwrap();
        }
        assert!(file_for(&dir, "/").is_some());
        assert!(file_for(&dir, "/sub/a%20b.js?v=1").is_some());
        for refused in [
            "/.env",
            "/server.key",
            "/../etc/passwd",
            "/%2e%2e/x",
            "//etc/passwd",
            "/server.key.",
            "/server.key%20",
            "/server.key::$DATA",
        ] {
            assert!(file_for(&dir, refused).is_none(), "{refused}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
