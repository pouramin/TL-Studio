//! Shows the project in the browser. It listens on a port of its own, so the
//! pages in the project, which the agent wrote, are a different origin from
//! the controls and cannot use them.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tiny_http::{Header, Response, Server};
use tl_agent::site::{content_type, file_for};

pub type Root = Arc<Mutex<Option<PathBuf>>>;

pub fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("plain header")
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
    use std::fs;
    use tl_agent::site::file_for;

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
