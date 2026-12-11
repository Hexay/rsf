//! The start list: vanilla's det-invokes.txt frame 0 against ours' (`+rsf.detinvokes`, rsf-server
//! `determinism::invoke_dump`) as multisets of (handler, method, target type, repeat). Dues, ids and
//! places stay out of the key: boot phases and load-order ids aren't the contract, which invokes are.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

/// Ours' frame-0 dump in the run dir.
pub const OURS: &str = "ours-invokes.txt";

type Key = (String, String, String, String);

/// `None` when ours wrote no dump (a binary from before `+rsf.detinvokes`).
pub fn diff(store: &Path, out: &Path) -> Result<Option<Value>, String> {
    let Ok(ours) = std::fs::read_to_string(out.join(OURS)) else { return Ok(None) };
    let van = std::fs::read_to_string(store.join("det-invokes.txt")).map_err(|e| format!("{}: {e}", store.join("det-invokes.txt").display()))?;
    let (v, o) = (frame0(&van), frame0(&ours));
    let mut rows: Vec<(Key, i64, i64)> = v.keys().chain(o.keys()).collect::<std::collections::BTreeSet<_>>().into_iter()
        .map(|k| (k.clone(), v.get(k).copied().unwrap_or(0), o.get(k).copied().unwrap_or(0)))
        .filter(|r| r.1 != r.2)
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse((r.1 - r.2).abs()));
    let missing: i64 = rows.iter().map(|r| (r.1 - r.2).max(0)).sum();
    let extra: i64 = rows.iter().map(|r| (r.2 - r.1).max(0)).sum();
    Ok(Some(json!({
        "vanilla": v.values().sum::<i64>(),
        "ours": o.values().sum::<i64>(),
        "missing": missing,
        "extra": extra,
        "keys": rows.iter().take(20).map(|(k, a, b)| json!([format!("{} {} {} {}", k.0, k.1, k.2, k.3), a, b])).collect::<Vec<_>>(),
    })))
}

/// det-invokes.txt's frame-0 rows ("f handler index time method target-type net-id repeat …") by key.
fn frame0(text: &str) -> BTreeMap<Key, i64> {
    let mut m = BTreeMap::new();
    for p in text.lines().map(|l| l.split(' ').collect::<Vec<_>>()).filter(|p| p.len() >= 9 && p[0] == "0") {
        *m.entry((p[1].to_owned(), p[4].to_owned(), p[5].to_owned(), p[7].to_owned())).or_insert(0) += 1;
    }
    m
}

/// The report line: counts, then the largest gaps (`key vanilla/ours`).
pub fn line(s: &Value) -> String {
    let top: Vec<String> = s["keys"].as_array().into_iter().flatten().take(3).map(|k| format!("{} {}/{}", k[0].as_str().unwrap_or(""), k[1], k[2])).collect();
    format!("  start list (gates exact, not prefix): vanilla {}, ours {}, {} missing, {} extra{}\n", s["vanilla"], s["ours"], s["missing"], s["extra"], if top.is_empty() { String::new() } else { format!("; top {}", top.join(", ")) })
}

/// Whether the lists match.
pub fn same(s: &Value) -> bool {
    s["missing"] == 0 && s["extra"] == 0
}
