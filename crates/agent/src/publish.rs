//! Packs the web app into one file that a hosting service takes as it is.

use crate::audit;
use crate::site;
use ignore::WalkBuilder;
use std::io::{Cursor, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;

const MAX_BYTES: u64 = 100_000_000;

/// The zip of the app's files. Refuses if one of them holds a secret, as
/// everything in it will be public.
pub fn package(project: &Path) -> Result<Vec<u8>, String> {
    let dir = site::site_root(project).ok_or(
        "there is no page to publish yet (a project that needs building must be built first)",
    )?;
    let built = dir != project && project.join("package.json").is_file();
    let secrets: Vec<String> = audit::scan(&dir, built)
        .into_iter()
        .filter(|f| f.code == "S1")
        .map(|f| f.detail)
        .collect();
    if !secrets.is_empty() {
        return Err(format!(
            "not published: a secret is in {}",
            secrets.join(", ")
        ));
    }
    let fail = |e: zip::result::ZipError| e.to_string();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut total = 0;
    let walk = WalkBuilder::new(&dir)
        .require_git(false)
        .sort_by_file_path(Path::cmp)
        .filter_entry(|e| e.file_name() != "node_modules")
        .build();
    for entry in walk.flatten() {
        let Ok(relative) = entry.path().strip_prefix(&dir) else {
            continue;
        };
        let name = relative.to_string_lossy().replace('\\', "/");
        let is_file = entry.file_type().is_some_and(|t| t.is_file());
        // The same rules as for what a browser is handed.
        if !is_file
            || site::file_for(&dir, &name.replace('%', "%25").replace(['?', '#'], "_")).is_none()
        {
            continue;
        }
        let content = std::fs::read(entry.path()).map_err(|e| format!("{name}: {e}"))?;
        total += content.len() as u64;
        if total > MAX_BYTES {
            return Err("the app is larger than 100 MB".into());
        }
        zip.start_file(name, SimpleFileOptions::default())
            .map_err(fail)?;
        zip.write_all(&content).map_err(|e| e.to_string())?;
    }
    Ok(zip.finish().map_err(fail)?.into_inner())
}
