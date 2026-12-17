//! `porttags board compare OLD NEW`: each fn whose state, causes or passes differ between two runs, under the commits that
//! can have changed it (`porttags changed` per commit), so a batch's fixes are told apart.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

use crate::progress::{Spelled, census_names};
use crate::{diff, select, vectors};

struct Side {
    run: Value,
    fns: serde_json::Map<String, Value>,
    missing: Vec<String>,
}

fn load(dir: &str) -> Result<Side, String> {
    let p = Path::new(dir).join("board.json");
    if !p.exists() {
        return Err(format!("{}: none; run `tools/board.py show {dir}` first", p.display()));
    }
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?).map_err(|e| format!("{}: {e}", p.display()))?;
    let missing = v["missing"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    let Value::Object(fns) = v["fns"].take() else { return Err(format!("{}: no fns", p.display())) };
    Ok(Side { run: v["run"].take(), fns, missing })
}

struct Move {
    text: String,
    /// `None`: neither better nor worse.
    better: Option<bool>,
}

const ORDER: [&str; 9] = ["fails", "unknown", "differs, bench incomplete", "can't run", "passes, part can't run", "weak: proves nothing", "weak: effects unchecked", "weak: one outcome", "verified"];

fn moved(a: Option<&Value>, b: Option<&Value>) -> Option<Move> {
    let state = |v: Option<&Value>| v.and_then(|v| v["state"].as_str()).unwrap_or("no input").to_owned();
    let n = |v: Option<&Value>, k: &str| v.and_then(|v| v[k].as_u64()).unwrap_or(0);
    let causes = |v: Option<&Value>| v.and_then(|v| v["causes"].as_object()).map(|m| m.keys().cloned().collect::<Vec<_>>().join(" + ")).unwrap_or_default();
    let (sa, sb, ca, cb) = (state(a), state(b), causes(a), causes(b));
    let (pa, pb, va, vb) = (n(a, "pass"), n(b, "pass"), n(a, "vectors"), n(b, "vectors"));
    if (&sa, &ca, pa, va) == (&sb, &cb, pb, vb) {
        return None;
    }
    let rank = |s: &str| ORDER.iter().position(|o| *o == s);
    // a run that can't tell says nothing about the fn
    let judged = sa != "unknown" && sb != "unknown";
    let better = match (rank(&sa), rank(&sb)) {
        (Some(x), Some(y)) if judged && x != y => Some(y > x),
        (Some(_), Some(_)) if judged && va == vb && pa != pb => Some(pb > pa),
        _ => None,
    };
    let mut text = if sa == sb { sa } else { format!("{sa} -> {sb}") };
    text.push_str(&format!("; pass {pa}/{va} -> {pb}/{vb}"));
    if va != vb {
        text.push_str(" (other vectors)");
    }
    match (ca == cb, ca.is_empty(), cb.is_empty()) {
        (true, _, _) => {}
        (_, _, true) => text.push_str(&format!("; was: {ca}")),
        (_, true, _) => text.push_str(&format!("; now: {cb}")),
        _ => text.push_str(&format!("; was: {ca}; now: {cb}")),
    }
    Some(Move { text, better })
}

pub fn compare(old: &str, new: &str, top: usize) -> Result<u8, String> {
    let (a, b) = (load(old)?, load(new)?);
    if a.run["only"] != b.run["only"] {
        return Err("one run is a group's rerun (--only), the other isn't the same: their fns' states don't compare".into());
    }
    for (n, s) in [(old, &a), (new, &b)] {
        for m in &s.missing {
            println!("{n}: HARNESS INCOMPLETE: {m}");
        }
    }
    if a.run["sets"].as_object().map(|m| m.keys().collect::<Vec<_>>()) != b.run["sets"].as_object().map(|m| m.keys().collect::<Vec<_>>()) {
        println!("the runs read different sets: {} / {}", a.run["sets"], b.run["sets"]);
    }
    let names: BTreeSet<&String> = a.fns.keys().chain(b.fns.keys()).collect();
    let moves: BTreeMap<&String, Move> = names.into_iter().filter_map(|n| moved(a.fns.get(n), b.fns.get(n)).map(|m| (n, m))).collect();
    let count = |x: Option<bool>| moves.values().filter(|m| m.better == x).count();
    println!("{} fns moved: {} better, {} worse, {} neither", moves.len(), count(Some(true)), count(Some(false)), count(None));
    let mut states: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for n in moves.keys() {
        let s = |x: &Side| ORDER.into_iter().find(|o| x.fns.get(*n).is_some_and(|v| v["state"] == *o)).unwrap_or("no input");
        *states.entry((s(&a), s(&b))).or_default() += 1;
    }
    states.iter().filter(|((x, y), _)| x != y).for_each(|((x, y), n)| println!("  {n:>5}  {x} -> {y}"));
    let commits = commits(&a.run, &b.run)?;
    let mut left: BTreeSet<&String> = moves.keys().copied().collect();
    for c in &commits {
        let hit: Vec<&String> = moves.keys().copied().filter(|n| c.tags.contains(*n)).collect();
        if hit.is_empty() && c.all.is_none() {
            continue;
        }
        println!("\n{} {}", &c.sha[..9.min(c.sha.len())], c.subject);
        if let Some(why) = &c.all {
            println!("  can change every fn: {why}");
        }
        list(&hit, &moves, top, |n| commits.iter().filter(|o| o.tags.contains(n)).count());
        hit.iter().for_each(|n| {
            left.remove(*n);
        });
    }
    if !left.is_empty() {
        println!("\nno commit between the runs changes these fns' own code ({}):", if commits.is_empty() { "same commit" } else { "a callee, a vector, or an `every fn` commit above" });
        list(&left.into_iter().collect::<Vec<_>>(), &moves, top, |_| 1);
    }
    Ok(u8::from(count(Some(false)) > 0))
}

/// Worse ones first; `by` = how many commits can have moved the fn.
fn list(fns: &[&String], moves: &BTreeMap<&String, Move>, top: usize, by: impl Fn(&String) -> usize) {
    let mut v = fns.to_vec();
    v.sort_by_key(|n| (moves[n].better.map_or(1, |b| if b { 2 } else { 0 }), *n));
    for n in v.iter().take(top) {
        let m = &moves[*n];
        let mark = match m.better {
            Some(true) => '+',
            Some(false) => '-',
            None => ' ',
        };
        let many = by(n);
        println!("  {mark} {n}: {}{}", m.text, if many > 1 { format!(" [{many} commits touch it]") } else { String::new() });
    }
    if v.len() > top {
        println!("    {} more (--top)", v.len() - top);
    }
}

struct Commit {
    sha: String,
    subject: String,
    all: Option<String>,
    tags: BTreeSet<String>,
}

/// The commits between the runs that touch what a vector can see, oldest first, then the new run's uncommitted diff.
fn commits(a: &Value, b: &Value) -> Result<Vec<Commit>, String> {
    let sha = |r: &Value| r["sha"].as_str().unwrap_or_default().to_owned();
    let (x, y) = (sha(a), sha(b));
    if diff::git(&["merge-base", "--is-ancestor", &x, &y]).is_err() {
        println!("{x} isn't an ancestor of {y}: only {y}'s side of their split is attributed");
    }
    let census = vectors::census_methods()?;
    let spelled = Spelled::new(&census);
    let tags = |t: BTreeSet<String>| spelled.canonical(census_names(t));
    let log = diff::git(&["log", "--reverse", "--no-merges", "--format=%H %s", &format!("{x}..{y}"), "--", "crates", "data/vectors"])?;
    let mut out = Vec::new();
    for (sha, subject) in log.lines().filter_map(|l| l.split_once(' ')) {
        let (all, t) = select::changed_tags(&format!("{sha}^"), Some(sha))?;
        // a regress entry's pins: no vector reads them
        let all = all.into_iter().find(|r| !r.starts_with("data/tracked/"));
        out.push(Commit { sha: sha.to_owned(), subject: subject.to_owned(), all, tags: tags(t) });
    }
    for (r, s) in [(a, &x), (b, &y)] {
        if r["dirty"] == true {
            out.push(Commit { sha: s.clone(), subject: format!("+ uncommitted edits ({}): not attributed", r["bins"]), all: Some("uncommitted edits".into()), tags: BTreeSet::new() });
        }
    }
    Ok(out)
}
