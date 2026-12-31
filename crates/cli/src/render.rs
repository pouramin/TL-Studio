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
    match result.definitions {
        0 => {
            let _ = writeln!(out, "`{name}` is not defined in this project.");
        }
        1 => {}
        n => {
            let _ = writeln!(
                out,
                "Uncertain: {n} symbols are named `{name}`. Calls are matched by name; read them to confirm."
            );
        }
    }
    if result.calls.is_empty() {
        out.push_str("No direct calls found. Dynamic calls and references are not tracked.\n");
    }
    for c in &result.calls {
        let _ = writeln!(
            out,
            "[{}] {}:{} {} -> {}",
            c.depth,
            c.path,
            c.line,
            c.caller.as_deref().unwrap_or("<top level>"),
            c.callee
        );
    }
    if result.truncated {
        out.push_str("Result truncated. Lower the depth or raise the limit.\n");
    }
    out
}
