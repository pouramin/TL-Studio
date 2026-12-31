//! Compact text output. Every character here costs the model tokens.

use std::fmt::Write;
use tl_memory::{Callers, Symbol};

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
        "All indexed call expressions are listed; no need to search for them again. \
         Uses that are not calls (passing the function as a value, interface declarations) are not.\n",
    );
    if result.truncated {
        out.push_str("Result truncated. Lower the depth or raise the limit.\n");
    }
    out
}
