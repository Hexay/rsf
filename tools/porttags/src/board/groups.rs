//! The non-passing fns grouped by cause (cause.rs), ranked by called fns, then by their census calls.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use serde_json::json;

use super::Scope;
use super::judge::{Case, Judged, State};

pub struct Group {
    id: String,
    cause: String,
    /// Census-called fns it blocks, then the others.
    fns: BTreeSet<String>,
    uncalled: BTreeSet<String>,
    /// Called fns with no other cause: what fixing it alone would free.
    only: usize,
    calls: u64,
    cases: Vec<Case>,
}

pub fn rank(prefix: &str, best: &BTreeMap<String, (String, Judged)>, s: &Scope) -> Vec<Group> {
    let mut by: BTreeMap<&str, Group> = BTreeMap::new();
    for (n, (_, j)) in best.iter().filter(|(_, (_, j))| matches!(j.state, State::Fails | State::Unknown | State::Unbuilt | State::CantRun | State::Partly)) {
        for (c, cases) in &j.causes {
            let g = by.entry(c).or_insert_with(|| Group { id: String::new(), cause: c.clone(), fns: BTreeSet::new(), uncalled: BTreeSet::new(), only: 0, calls: 0, cases: Vec::new() });
            match s.census.get(n) {
                Some(m) => {
                    g.fns.insert(n.clone());
                    g.calls += m.calls;
                    g.only += usize::from(j.causes.len() == 1);
                }
                None => {
                    g.uncalled.insert(n.clone());
                }
            }
            g.cases.extend(cases.iter().cloned());
        }
    }
    let mut v: Vec<Group> = by.into_values().collect();
    v.sort_by_key(|g| std::cmp::Reverse((g.fns.len(), g.calls, g.uncalled.len())));
    for (i, g) in v.iter_mut().enumerate() {
        g.id = format!("{prefix}{}", i + 1);
        // two census methods can share a vector name
        g.cases.sort_by(|a, b| (&a.key, &a.src).cmp(&(&b.key, &b.src)));
        g.cases.dedup_by(|a, b| a.src != "*" && (&a.key, &a.src) == (&b.key, &b.src));
    }
    v
}

pub fn print(groups: &[Group], best: &BTreeMap<String, (String, Judged)>, top: usize, run: &str) {
    println!("\n{:<5} {:>5} {:>5} {:>12} {:>8}  cause", "group", "fns", "only", "census calls", "vectors");
    for g in groups.iter().take(top) {
        println!("{:<5} {:>5} {:>5} {:>12} {:>8}  {}", g.id, g.fns.len(), g.only, g.calls, g.cases.len(), g.cause);
        if let Some(c) = g.cases.first() {
            let text: String = c.text.chars().take(140).collect();
            println!("{:>5} e.g. {} {}{}", "", c.key, c.src, if text.is_empty() { String::new() } else { format!(": {text}") });
        }
        println!("{:>5} tools/board.py run --only {run}:{}", "", g.id);
    }
    let rest: BTreeSet<&String> = groups.iter().skip(top).flat_map(|g| &g.fns).collect();
    if groups.len() > top {
        println!("{} more groups, {} fns (--top N; groups.json)", groups.len() - top, rest.len());
    }
    let odd: BTreeSet<&String> = groups.iter().filter(|g| g.cause.starts_with("unclassified")).flat_map(|g| g.fns.iter().chain(&g.uncalled)).collect();
    if !odd.is_empty() {
        println!("unclassified texts: {} fns (board/cause.rs doesn't know them)", odd.len());
    }
    let shown = groups.iter().flat_map(|g| g.fns.iter().chain(&g.uncalled)).collect::<BTreeSet<_>>().len();
    let blocked = best.values().filter(|(_, j)| j.state < State::Weak).count();
    if shown != blocked {
        println!("BUG: {blocked} fns don't pass, the groups hold {shown}");
    }
}

/// `groups.json`, and each group's vectors as RSF_BOARD_ONLY takes them.
pub fn write(dir: &Path, groups: &[Group]) -> Result<(), String> {
    let err = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let d = dir.join("groups");
    std::fs::create_dir_all(&d).map_err(|e| err(&d, e))?;
    let mut all = Vec::new();
    for g in groups {
        let legs: BTreeSet<&str> = g.cases.iter().map(|c| c.leg.as_str()).filter(|l| !l.is_empty()).collect();
        // no record names no leg: board.py runs every leg of the side
        let legs = if g.cases.iter().any(|c| c.src == "*") { BTreeSet::new() } else { legs };
        let lines: BTreeSet<(&str, &str)> = g.cases.iter().map(|c| (c.key.as_str(), c.src.as_str())).collect();
        let mut only = String::new();
        for (k, s) in lines {
            _ = writeln!(only, "{k}\t{s}");
        }
        let p = d.join(format!("{}.only", g.id));
        std::fs::write(&p, only).map_err(|e| err(&p, e))?;
        all.push(json!({ "id": g.id, "cause": g.cause, "fns": g.fns, "not_called": g.uncalled, "only": g.only, "calls": g.calls, "vectors": g.cases.len(), "legs": legs }));
    }
    let p = dir.join("groups.json");
    std::fs::write(&p, serde_json::Value::from(all).to_string()).map_err(|e| err(&p, e))
}
