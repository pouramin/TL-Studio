//! TL Studio in a window of its own: the same page the `tls web` command
//! serves, shown by the system's webview. The page gets no access to the
//! window or the system beyond what any web page has.

// No console window beside the program on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use tauri::webview::{DownloadEvent, NewWindowResponse};
use tauri::{Manager, RunEvent, Url, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

fn main() -> ExitCode {
    // Before Tauri starts threads: this may change the environment.
    match tl_cli::Desktop::start().and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run(server: tl_cli::Desktop) -> Result<(), String> {
    let server = Arc::new(server);
    let page: Url = server
        .url()
        .parse()
        .map_err(|_| "the page has no address")?;
    let home = page.origin();
    let lending = server.clone();
    let app = tauri::Builder::default()
        // Used from here only: the page has no way to call it.
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let (chooser, inspector) = (app.handle().clone(), app.handle().clone());
            lending.attach(tl_cli::Shell {
                // Called from the server's thread, which may wait.
                pick_folder: Box::new(move || {
                    let mut dialog = chooser.dialog().file();
                    if let Some(window) = chooser.get_webview_window("main") {
                        dialog = dialog.set_parent(&window);
                    }
                    dialog.blocking_pick_folder()?.into_path().ok()
                }),
                devtools: Box::new(move || {
                    if let Some(window) = inspector.get_webview_window("main") {
                        window.open_devtools();
                    }
                }),
            });
            let downloads = app.handle().clone();
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(page.clone()))
                .title("TL Studio")
                .inner_size(1200.0, 800.0)
                .min_inner_size(420.0, 500.0)
                // Only our own page is shown in this window; the preview is a
                // frame inside it, on another port of the same computer.
                .on_navigation(move |url| url.origin() == home || is_local(url))
                // Links that ask for a new tab go to the person's browser.
                .on_new_window(|url, _| {
                    browse(&url);
                    NewWindowResponse::Deny
                })
                .on_download(move |_, event| {
                    if let DownloadEvent::Requested { destination, .. } = event
                        && let Ok(folder) = downloads.path().download_dir()
                    {
                        *destination = free_name(&folder, "site", "zip");
                    }
                    true
                })
                .build()?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .map_err(|e| e.to_string())?;
    let closing = server.clone();
    app.run(move |_, event| {
        if let RunEvent::Exit = event {
            closing.stop();
        }
    });
    Ok(())
}

fn is_local(url: &Url) -> bool {
    url.scheme() == "http" && matches!(url.host_str(), Some("127.0.0.1" | "localhost"))
}

/// Only web addresses are handed to the system, never files or programs.
fn browse(url: &Url) {
    if !matches!(url.scheme(), "http" | "https") {
        return;
    }
    let (program, first): (&str, &[&str]) = if cfg!(windows) {
        // Not `cmd /C start`, which reads `&` in an address as a command.
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else if cfg!(target_os = "macos") {
        ("open", &[])
    } else {
        ("xdg-open", &[])
    };
    let _ = std::process::Command::new(program)
        .args(first)
        .arg(url.as_str())
        .spawn();
}

/// `site.zip`, or `site-2.zip` and so on, so nothing is written over.
fn free_name(folder: &Path, stem: &str, ext: &str) -> std::path::PathBuf {
    let mut path = folder.join(format!("{stem}.{ext}"));
    let mut number = 2;
    while path.exists() {
        path = folder.join(format!("{stem}-{number}.{ext}"));
        number += 1;
    }
    path
}
