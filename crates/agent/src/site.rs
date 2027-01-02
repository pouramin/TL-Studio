//! A project's pages as a browser gets them: which folder they are in, which
//! files may be handed out, and a small server for looking at them.

use crate::tools::off_limits;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Component, Path, PathBuf};

pub fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "pdf" => "application/pdf",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" => "audio/ogg",
        "m4a" => "audio/mp4",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        _ => "text/plain; charset=utf-8",
    }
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

/// The file a URL asks for: inside `root`, no links followed, nothing hidden
/// and no secrets.
pub fn file_for(root: &Path, url: &str) -> Option<PathBuf> {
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
        if fs::symlink_metadata(&full).is_ok_and(|m| m.file_type().is_symlink()) {
            return None;
        }
    }
    // Whatever the checks above missed, nothing outside is handed out.
    if !fs::canonicalize(&full)
        .ok()?
        .starts_with(fs::canonicalize(root).ok()?)
    {
        return None;
    }
    let allowed = !off_limits(full.strip_prefix(root).ok()?);
    (allowed && full.is_file()).then_some(full)
}

/// The folder whose files are the web app, if the project has one that can be
/// shown without a server of its own.
pub fn site_root(root: &Path) -> Option<PathBuf> {
    let has_page = |dir: &str| root.join(dir).join("index.html").is_file();
    let built = ["dist", "build", "out"];
    // With a package.json the top page usually needs building first.
    let folders: &[&str] = if root.join("package.json").is_file() {
        &built
    } else {
        &["", "public", "dist"]
    };
    folders
        .iter()
        .find(|dir| has_page(dir))
        .map(|dir| root.join(dir))
}

/// Serves `root` to this machine until the program ends; returns the address.
pub fn serve(root: PathBuf) -> std::io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let host = listener.local_addr()?.to_string();
    let url = format!("http://{host}/");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (root, host) = (root.clone(), host.clone());
            std::thread::spawn(move || -> std::io::Result<()> {
                let mut reader = BufReader::new(stream.try_clone()?).take(16 * 1024);
                let mut first = String::new();
                reader.read_line(&mut first)?;
                let mut line = String::new();
                // A page elsewhere that points its own name here (DNS
                // rebinding) sends that name as the host.
                let mut ours = false;
                while reader.read_line(&mut line)? > 2 {
                    ours |= line.split_once(':').is_some_and(|(name, value)| {
                        name.eq_ignore_ascii_case("host") && value.trim() == host
                    });
                    line.clear();
                }
                if !ours {
                    return (&stream).write_all(b"HTTP/1.1 403 Forbidden\r\n\r\n");
                }
                let path = first.split(' ').nth(1).unwrap_or("/");
                let found = file_for(&root, path)
                    .and_then(|file| Some((fs::read(&file).ok()?, content_type(file.to_str()?))));
                let (status, kind, body) = match found {
                    Some((body, kind)) => ("200 OK", kind, body),
                    // The browser asks for this on its own.
                    None if path == "/favicon.ico" => {
                        ("204 No Content", "image/x-icon", Vec::new())
                    }
                    None => ("404 Not Found", "text/plain", Vec::new()),
                };
                let mut stream = stream;
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
                     Cache-Control: no-store\r\nConnection: close\r\n\r\n",
                    body.len()
                )?;
                stream.write_all(&body)
            });
        }
    });
    Ok(url)
}
