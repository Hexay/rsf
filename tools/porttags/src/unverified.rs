//! `porttags unverified --status FILE [--rev REV]`: the covered census methods at REV that don't
//! pass their vectors ([`vectors::passes`] in a tests/vectors.rs status, e.g.
//! out/vectors-baseline/<sha>.json), one `system<TAB>method<TAB>calls` line each, most calls first.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::{progress, vectors};

pub fn unverified(rev: &str, status: &str) -> Result<u8, String> {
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
        let sys = census[*m].systems.iter().next().map_or("(none)", String::as_str);
        println!("{sys}\t{m}\t{calls}");
    }
    eprintln!("porttags unverified: {} covered, {} vector-passing, {} not", covered.len(), covered.len() - rows.len(), rows.len());
    Ok(0)
}
