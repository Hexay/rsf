//! `porttags progress`'s proof split (docs/net/replay/REGRESS.md § Port progress): a covered
//! called method is verified when `data/vectors/**/<T.M>.jsonl` exists at the rev, or (current
//! tree only) its tag is in an `out/regress/*/coverage.json` hit list and no shared fn records
//! it (shared.rs: an entry hit there is no proof the method ran). Plus the `TODO(exact)`
//! count and the per-system table.

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use serde_json::Value;

use crate::vectors::Called;
use crate::{diff, tagline};

const VECTORS: &str = "data/vectors";
const REGRESS: &str = "out/regress";
/// Split so this file's own source doesn't count.
pub const TODO_EXACT: &str = concat!("TODO", "(exact)");

/// Methods with a `<T.M>.jsonl` under data/vectors at `rev`.
pub fn vectors_at(rev: &str) -> Result<BTreeSet<String>, String> {
    Ok(vector_stems(&diff::git(&["ls-tree", "-r", "--name-only", rev, "--", VECTORS])?))
}

pub fn vector_stems(ls: &str) -> BTreeSet<String> {
    ls.lines().filter_map(|p| p.rsplit('/').next()?.strip_suffix(".jsonl")).map(str::to_owned).collect()
}

/// The union of every `out/regress/*/coverage.json` `hits` list.
pub fn regress_hits() -> Result<BTreeSet<String>, String> {
    let mut out = BTreeSet::new();
    let Ok(rd) = std::fs::read_dir(REGRESS) else { return Ok(out) };
    for p in rd.filter_map(Result::ok).map(|e| e.path().join("coverage.json")) {
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
        out.extend(parse_hits(&text).map_err(|e| format!("{}: {e}", p.display()))?);
    }
    Ok(out)
}

pub fn parse_hits(text: &str) -> Result<Vec<String>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    Ok(v["hits"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect())
}

/// Lines containing `TODO(exact)` under tagline::ROOTS at `rev`.
pub fn todo_exact_at(rev: &str) -> Result<usize, String> {
    let mut args = vec!["grep", "-c", "-F", TODO_EXACT, rev, "--"];
    args.extend(tagline::ROOTS);
    let out = Command::new("git").args(&args).output().map_err(|e| format!("git: {e}"))?;
    match out.status.code() {
        Some(0) => Ok(sum_counts(&String::from_utf8_lossy(&out.stdout))),
        Some(1) => Ok(0),
        _ => Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim())),
    }
}

/// Sum of `git grep -c`'s `rev:path:N` lines.
pub fn sum_counts(out: &str) -> usize {
    out.lines().filter_map(|l| l.rsplit_once(':')?.1.trim().parse::<usize>().ok()).sum()
}

/// The covered methods with evidence.
pub fn verified<'a>(covered: &BTreeSet<&'a String>, evidence: &BTreeSet<String>) -> BTreeSet<&'a String> {
    covered.iter().copied().filter(|n| evidence.contains(*n)).collect()
}

#[derive(Debug, PartialEq)]
pub struct SysRow {
    pub system: String,
    pub called: usize,
    pub covered: usize,
    pub verified: usize,
}

/// One row per census system (`(none)` = no system claims it), most unported first.
pub fn systems(census: &BTreeMap<String, Called>, covered: &BTreeSet<&String>, verified: &BTreeSet<&String>) -> Vec<SysRow> {
    let none = BTreeSet::from(["(none)".to_owned()]);
    let mut by: BTreeMap<&str, SysRow> = BTreeMap::new();
    for (name, c) in census {
        for s in if c.systems.is_empty() { &none } else { &c.systems } {
            let r = by.entry(s).or_insert_with(|| SysRow { system: s.clone(), called: 0, covered: 0, verified: 0 });
            r.called += 1;
            r.covered += usize::from(covered.contains(name));
            r.verified += usize::from(verified.contains(name));
        }
    }
    let mut rows: Vec<SysRow> = by.into_values().collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.called - r.covered));
    rows
}

pub fn print_systems(rows: &[SysRow], top: usize) {
    println!("\n{:<16} {:>7} {:>8} {:>9} {:>9}", "system", "called", "covered", "verified", "unported");
    for r in rows.iter().take(top) {
        println!("{:<16} {:>7} {:>8} {:>9} {:>9}", r.system, r.called, r.covered, r.verified, r.called - r.covered);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stems_over_every_layout() {
        let ls = "data/vectors/A.B.jsonl\ndata/vectors/server/heli/C+D.E.jsonl\ndata/vectors/io-logic/F.G.jsonl\ndata/vectors/server/README.md\n";
        assert_eq!(vector_stems(ls), BTreeSet::from(["A.B".to_owned(), "C+D.E".to_owned(), "F.G".to_owned()]));
    }

    #[test]
    fn hits_of_coverage_json() {
        assert_eq!(parse_hits(r#"{"hits":["A.B","C.D"],"instrumented":["X.Y"]}"#), Ok(vec!["A.B".to_owned(), "C.D".to_owned()]));
        assert_eq!(parse_hits(r#"{"instrumented":[]}"#), Ok(vec![]));
    }

    #[test]
    fn grep_counts_sum() {
        assert_eq!(sum_counts("HEAD:crates/a.rs:3\nHEAD:tools/b c.rs:2\n"), 5);
        assert_eq!(sum_counts(""), 0);
    }

    #[test]
    fn rows_per_system() {
        let c = |s: &[&str]| Called { calls: 1, systems: s.iter().map(|s| s.to_string()).collect() };
        let census: BTreeMap<String, Called> =
            [("A.a", c(&["io"])), ("A.b", c(&["io", "ai"])), ("A.c", c(&["ai"])), ("A.d", c(&[]))].into_iter().map(|(n, c)| (n.to_owned(), c)).collect();
        let names: Vec<&String> = census.keys().collect();
        let covered = BTreeSet::from([names[0], names[1]]);
        let ev = BTreeSet::from(["A.b".to_owned(), "A.c".to_owned()]);
        let ver = verified(&covered, &ev);
        assert_eq!(ver, BTreeSet::from([names[1]]));
        let rows = systems(&census, &covered, &ver);
        let sys: Vec<&str> = rows.iter().map(|r| r.system.as_str()).collect();
        assert_eq!(sys, ["(none)", "ai", "io"]);
        assert_eq!(rows[0], SysRow { system: "(none)".into(), called: 1, covered: 0, verified: 0 });
        assert_eq!(rows[1], SysRow { system: "ai".into(), called: 2, covered: 1, verified: 1 });
        assert_eq!(rows[2], SysRow { system: "io".into(), called: 2, covered: 2, verified: 1 });
    }
}
