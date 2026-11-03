//! RPC ids our server handles, read from its source: a surface RPC counts when its id appears as
//! a numeric literal or its name as a string literal (constants, `StringPool` lookups, name
//! tables, `match` arms). Handlers match ids at run time with no registry, and a runtime
//! "unhandled" note cannot tell a missing handler from an RPC aimed at the wrong entity type.
//! Over-counts the few names on `rpc_server::IGNORED`; `hot` only weights draws, so that's fine.

use std::collections::HashSet;
use std::path::Path;

use crate::generate::surface::Surface;

pub const SERVER_SRC: &str = "crates/rsf-server/src";

/// Surface RPC ids the server source references; empty when `src` is absent.
pub fn scan(src: &Path, surface: &Surface) -> HashSet<u32> {
    let (mut numbers, mut strings) = (HashSet::new(), HashSet::new());
    walk(src, &mut |text| {
        numbers.extend(numeric_literals(text));
        // Per line: a `'"'` char literal desyncs quote pairing for one line, not the file.
        strings.extend(text.lines().flat_map(string_literals).map(str::to_owned));
    });
    surface
        .rpcs
        .iter()
        .filter(|r| numbers.contains(&r.id) || strings.contains(r.name.as_str()))
        .map(|r| r.id)
        .collect()
}

fn walk(dir: &Path, f: &mut impl FnMut(&str)) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, f);
        } else if p.extension().is_some_and(|x| x == "rs")
            && let Ok(text) = std::fs::read_to_string(&p)
        {
            f(&text);
        }
    }
}

/// Decimal literals (`_` separators allowed) that fit a u32.
fn numeric_literals(text: &str) -> impl Iterator<Item = u32> + '_ {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|t| t.starts_with(|c: char| c.is_ascii_digit()))
        .filter_map(|t| t.replace('_', "").parse().ok())
}

/// The contents of `"…"` literals that look like identifiers.
fn string_literals(text: &str) -> impl Iterator<Item = &str> {
    text.split('"')
        .skip(1)
        .step_by(2)
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

#[cfg(test)]
mod tests {
    use super::{numeric_literals, string_literals};

    #[test]
    fn reads_every_reference_form() {
        let src = r#"pub const B: u32 = 1_552_640_099;
            ("RPC_OpenStorage", Rpc::Storage), "InitiateCall" => f, rpc_id(world, "DoDrink")
            tracing::info!("not an rpc: {x}"); let x = v2;"#;
        assert_eq!(numeric_literals(src).collect::<Vec<_>>(), [1_552_640_099]);
        assert_eq!(string_literals(src).collect::<Vec<_>>(), ["RPC_OpenStorage", "InitiateCall", "DoDrink"]);
    }
}
