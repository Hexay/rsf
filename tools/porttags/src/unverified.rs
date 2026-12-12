//! `porttags unverified --status FILE [--rev REV]`: the covered census methods at REV that don't
//! pass their vectors ([`vectors::passes`] in a tests/vectors.rs status, e.g.
//! out/vectors-baseline/<sha>.json), one `system<TAB>method<TAB>calls` line each, most calls first.
//! `--emit-args`: instead, `rsre emit`'s args for them, one `Type.Method(params)` per overload vanilla
//! called (its census key), so an overloaded name resolves without an ambiguity error.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::{progress, vectors};

pub fn unverified(rev: &str, status: &str, emit_args: bool) -> Result<u8, String> {
    let census = vectors::census_methods()?;
    if census.is_empty() {
        return Err("no out/census/<build>.json: run `rsre census` (tools/rsre/README.md § census)".into());
    }
    let covered = progress::called(&progress::tags_at(rev)?, &census);
    let text = std::fs::read_to_string(status).map_err(|e| format!("{status}: {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{status}: {e}"))?;
    let passing: BTreeSet<String> =
        v.as_object().into_iter().flatten().filter(|(_, c)| vectors::passes(c)).map(|(k, _)| progress::census_name(k)).collect();
    let passing = progress::called(&passing, &census);
    let mut rows: Vec<(&String, u64)> = covered.difference(&passing).map(|m| (*m, census[*m].calls)).collect();
    rows.sort_by_key(|&(m, calls)| (std::cmp::Reverse(calls), m));
    for (m, calls) in &rows {
        if emit_args {
            for key in &census[*m].keys {
                let params = key.find('(').map_or("()", |i| &key[i..]);
                println!("{m}{}", without_modifiers(params));
            }
            continue;
        }
        let sys = census[*m].systems.iter().next().map_or("(none)", String::as_str);
        println!("{sys}\t{m}\t{calls}");
    }
    eprintln!("porttags unverified: {} covered, {} vector-passing, {} not", covered.len(), covered.len() - rows.len(), rows.len());
    Ok(0)
}

/// A census param list without Cecil's ` modreq(…)`/` modopt(…)` (an `in` param's), which no hint spells.
fn without_modifiers(params: &str) -> String {
    let mut out = params.to_owned();
    for m in [" modreq(", " modopt("] {
        while let Some(i) = out.find(m) {
            let close = out[i + m.len()..].find(')').map_or(out.len(), |j| i + m.len() + j + 1);
            out.replace_range(i..close, "");
        }
    }
    out
}
