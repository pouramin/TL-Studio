//! Compact text output. Every character here costs the model tokens.

use crate::{Callers, Symbol};
use std::fmt::Write;

pub fn symbols(list: &[Symbol], empty: &str) -> String {
    if list.is_empty() {
        return empty.to_string();
    }
    let mut out = String::new();
    for s in list {
        let _ = writeln!(
            out,
            "{}:{}-{} {} {}",
            s.path, s.line, s.end_line, s.kind, s.signature
        );
    }
    out
}

pub fn callers(name: &str, result: &Callers) -> String {
    let mut out = String::new();
    match result.definitions.as_slice() {
        [] => {
            let _ = writeln!(out, "`{name}` is not defined in this project.");
        }
        [d] => {
            let _ = writeln!(
                out,
                "`{name}` has one definition: {}:{} {}",
                d.path, d.line, d.signature
            );
        }
        many => {
            let _ = writeln!(
                out,
                "Uncertain: {} symbols are named `{name}`. Calls are matched by name, so some may target another one:",
                many.len()
            );
            for d in many {
                let _ = writeln!(out, "  {}:{} {}", d.path, d.line, d.signature);
            }
        }
    }
    if result.calls.is_empty() {
        out.push_str("No direct calls found.\n");
    } else {
        out.push_str("Call sites, as [depth] path:line in caller: source line\n");
    }
    for c in &result.calls {
        let _ = writeln!(
            out,
            "[{}] {}:{} in {}: {}",
            c.depth,
            c.path,
            c.line,
            c.caller.as_deref().unwrap_or("<top level>"),
            c.text
        );
    }
    out.push_str(
        "These are the calls the index found by name. Uses that are not calls (passing the \
         function as a value, interface declarations) are not listed.\n",
    );
    if !result.unsure.is_empty() {
        let shown: Vec<&str> = result.unsure.iter().take(5).map(String::as_str).collect();
        let _ = writeln!(
            out,
            "Incomplete: {} file(s) mention `{name}` but could not be fully parsed; search them: {}",
            result.unsure.len(),
            shown.join(", ")
        );
    }
    if result.truncated {
        out.push_str("Result truncated. Lower the depth or raise the limit.\n");
    }
    out
}

/// Lines that name `name` without calling it; a rename must change them too.
pub fn mentions(found: &[(String, usize, String)]) -> String {
    let mut out = String::new();
    if !found.is_empty() {
        out.push_str("Also named here, without a call (passed on, imported, exported):\n");
        for (path, line, text) in found {
            out.push_str(&format!("{path}:{line}: {text}\n"));
        }
    }
    out
}

pub fn problems(found: &[crate::Problem]) -> String {
    if found.is_empty() {
        return "No contradictions found.\n".into();
    }
    found
        .iter()
        .map(|p| format!("{}:{}: {}\n", p.path, p.line, p.message))
        .collect()
}

pub fn dependencies(found: &crate::Dependencies) -> String {
    let mut out = String::from("Imports:\n");
    for (line, spec, file) in &found.imports {
        match file {
            Some(file) => out.push_str(&format!("  {line}: {spec} -> {file}\n")),
            None => out.push_str(&format!("  {line}: {spec}\n")),
        }
    }
    out.push_str("Imported by:\n");
    for (path, line) in &found.imported_by {
        out.push_str(&format!("  {path}:{line}\n"));
    }
    out
}
