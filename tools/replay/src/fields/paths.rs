//! The field paths of a message that hold more than their default.

use std::collections::BTreeSet;
use std::fmt::Debug;

/// `a.b.c` for every leaf of `m` that is no default; a list's items share one path. Read off the pretty
/// `Debug`, the one form every generated message has.
pub fn filled(m: &impl Debug) -> BTreeSet<String> {
    let text = format!("{m:#?}");
    let mut out = BTreeSet::new();
    let mut open: Vec<(usize, &str)> = Vec::new();
    for line in text.lines() {
        let body = line.trim_start();
        let depth = line.len() - body.len();
        while open.last().is_some_and(|o| o.0 >= depth) {
            open.pop();
        }
        let (name, value) = named(body);
        if value.ends_with(['{', '(', '[']) {
            open.extend(name.map(|n| (depth, n)));
        } else if !is_default(value.trim_end_matches(',')) {
            out.insert(open.iter().map(|o| o.1).chain(name).collect::<Vec<_>>().join("."));
        }
    }
    out
}

/// `name: value`, or the bare value of a list item or a tuple.
fn named(body: &str) -> (Option<&str>, &str) {
    match body.split_once(": ") {
        Some((n, v)) if n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'#') => (Some(n), v),
        _ => (None, body),
    }
}

/// A closing bracket counts as one: it holds no value.
fn is_default(v: &str) -> bool {
    matches!(v, "0" | "0.0" | "-0.0" | "false" | "None" | "[]" | "\"\"" | "}" | ")" | "]")
}
