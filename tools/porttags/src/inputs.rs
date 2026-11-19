//! Non-source inputs of a replay: `data/` files and `Cargo.lock` (docs/net/REPLAY.md § Selective gate).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::diff;

/// Where a change to `data/…` file `path` can reach a replay: the code lines (`file`, line) of
/// closure sources (`include_str!` included) and regress tomls that spell its path; a replay
/// reads a data file through no other. Gotcha: matched on the top component (`data/surface`,
/// `data/probes.toml`), so paths built at runtime under it count; no code builds one from `"data/"` alone.
pub fn data_readers(path: &str, rev: Option<&str>, dirs: &[String]) -> Result<Vec<(String, usize)>, String> {
    let rest = path.strip_prefix("data/").unwrap_or(path);
    let needle = format!("data/{}", rest.split('/').next().unwrap_or(rest));
    let mut args = vec!["grep", "-n", "-F", "-e", needle.as_str()];
    args.extend(rev);
    args.push("--");
    args.push("data/regress/");
    args.extend(dirs.iter().map(String::as_str));
    let out = std::process::Command::new("git").args(&args).output().map_err(|e| format!("git grep: {e}"))?;
    if !matches!(out.status.code(), Some(0 | 1)) {
        return Err(format!("git grep {needle}: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text
        .lines()
        .map(|l| rev.and_then(|r| l.strip_prefix(&format!("{r}:"))).unwrap_or(l))
        .filter_map(|l| {
            let (f, rest) = l.split_once(':')?;
            let (n, code) = rest.split_once(':')?;
            Some((f, n.parse().ok()?, code.trim_start()))
        })
        .filter(|(f, _, code)| !crate::select::is_test(f) && !crate::select::outside_replay(f) && !prose(code))
        .map(|(f, n, _)| (f.to_owned(), n))
        .collect())
}

/// A comment line, or a regress toml's `note`.
fn prose(line: &str) -> bool {
    line.starts_with("//") || line.starts_with('#') || line.starts_with("note")
}

/// `[[package]]` name → its entries' text, from `Cargo.lock` at `rev`.
fn packages(rev: Option<&str>) -> BTreeMap<String, Vec<String>> {
    let lock = diff::content(rev, "Cargo.lock").and_then(|s| s.parse::<toml::Table>().ok()).unwrap_or_default();
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for p in lock.get("package").and_then(toml::Value::as_array).into_iter().flatten() {
        let name = p.get("name").and_then(toml::Value::as_str).unwrap_or_default().to_owned();
        out.entry(name).or_default().push(p.to_string());
    }
    out.values_mut().for_each(|v| v.sort());
    out
}

/// The `Cargo.lock` packages that differ between `old` and `new` and are in the replay's
/// closure (`deps::Closure::packages`); unparsable → `Err`.
pub fn lock_changes(old: Option<&str>, new: Option<&str>, closure: &HashSet<String>) -> Result<BTreeSet<String>, String> {
    let (a, b) = (packages(old), packages(new));
    if a.is_empty() || b.is_empty() {
        return Err("Cargo.lock unparsable".into());
    }
    let names: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    Ok(names.into_iter().filter(|n| a.get(*n) != b.get(*n) && closure.contains(*n)).cloned().collect())
}
