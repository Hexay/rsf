//! `porttags board`: what blocks the most fns now, from tools/board.py's records (docs/net/BOARD.md).
//! `show RUN` prints every fn's state and the ranked causes, and writes `board.json` (compare.rs reads it),
//! `groups.json` and `groups/<id>.only` (tools/board.py run --only). `compare OLD NEW`: compare.rs.

mod cause;
mod compare;
mod groups;
mod judge;
mod load;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use crate::progress::{Spelled, census_name};
use crate::vectors::Called;
use crate::{progress, vectors, verified};
use judge::{Judged, State};

pub fn board(args: &[String]) -> Result<u8, String> {
    let val = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).map(String::as_str);
    let top = val("--top").and_then(|n| n.parse().ok()).unwrap_or(25);
    match args {
        [c, run, ..] if c == "show" => show(run, top, val("--fn")),
        [c, old, new, ..] if c == "compare" => compare::compare(old, new, top),
        _ => Err("usage: porttags board show RUN [--top N] [--fn T.M] | compare OLD NEW [--top N]".into()),
    }
}

/// The census and the run's tree: which fns count.
struct Scope {
    census: BTreeMap<String, Called>,
    ported: BTreeSet<String>,
    proven: BTreeSet<String>,
}

impl Scope {
    fn at(rev: &str) -> Result<Self, String> {
        let census = vectors::census_methods()?;
        if census.is_empty() {
            return Err("no out/census/<build>.json: run `rsre census` (tools/rsre/README.md § census)".into());
        }
        let spelled = Spelled::new(&census);
        let ported = spelled.canonical(progress::tags_at(rev)?);
        let proven = spelled.canonical(progress::census_names(verified::oracle_at(rev)));
        Ok(Self { ported, proven, census })
    }
}

/// Per census method (or the vector's own name when the census has none), the worst of its vector names.
fn by_method(judged: &BTreeMap<String, Judged>, census: &BTreeMap<String, Called>) -> BTreeMap<String, (String, Judged)> {
    let spelled = Spelled::new(census);
    let mut out: BTreeMap<String, (String, Judged)> = BTreeMap::new();
    for (f, j) in judged {
        let own = census_name(f);
        let mut names: Vec<String> = spelled.census_of(&own).into_iter().cloned().collect();
        if names.is_empty() {
            names.push(own);
        }
        for n in names {
            if out.get(&n).is_none_or(|(_, o)| j.state < o.state) {
                out.insert(n, (f.clone(), j.clone()));
            }
        }
    }
    out
}

fn show(dir: &str, top: usize, only_fn: Option<&str>) -> Result<u8, String> {
    let run = load::run(dir)?;
    let scope = Scope::at(&run.sha)?;
    let (hand, emit) = (judge::side(&run, &run.hand, "hand"), judge::side(&run, &run.emit, "emit"));
    if let Some(f) = only_fn {
        return one(f, &run, [&hand, &emit]);
    }
    let best = by_method(&judge::best(&run, &hand, &emit), &scope.census);
    let sets: Vec<String> = run.meta["sets"].as_object().into_iter().flatten().map(|(k, _)| k.clone()).collect();
    println!("board {}: {} vectors of {} fns; sets {}", run.dir.display(), run.files.values().sum::<usize>(), load::fns(&run).len(), sets.join(", "));
    if run.meta["only"].is_string() {
        println!("  a rerun of {} only: states are over those vectors, not the fn's all", run.meta["only"]);
    }
    let missing: Vec<&String> = run.hand.missing.iter().chain(&run.emit.missing).collect();
    for m in &missing {
        println!("  HARNESS INCOMPLETE: {m}: what only it could answer is unknown");
    }
    if run.emit.legs == 0 {
        println!("  emitted bodies not run (--emit)");
    }
    states(&best, &scope);
    let main = groups::rank("G", &best, &scope);
    groups::print(&main, &best, top, run.dir.file_name().and_then(|n| n.to_str()).unwrap_or(dir));
    let mut all = main;
    if run.emit.legs > 0 {
        let e = by_method(&emit, &scope.census);
        let ranked = groups::rank("E", &e, &scope);
        println!("\nemitted bodies, every fn with a vector:");
        groups::print(&ranked, &e, top.min(10), run.dir.file_name().and_then(|n| n.to_str()).unwrap_or(dir));
        all.extend(ranked);
    }
    if run.meta["only"].is_null() {
        groups::write(&run.dir, &all)?;
    }
    let fns: BTreeMap<&String, _> = best.iter().map(|(n, (f, j))| {
        let mut o = j.json();
        o["fn"] = f.as_str().into();
        o["oracle"] = scope.proven.contains(n).into();
        o["called"] = scope.census.contains_key(n).into();
        (n, o)
    }).collect();
    let text = json!({ "run": run.meta, "missing": missing, "fns": fns }).to_string();
    std::fs::write(run.dir.join("board.json"), text).map_err(|e| format!("{}/board.json: {e}", run.dir.display()))?;
    Ok(0)
}

/// The fn counts: the census's methods, and beside them the fns with vectors it doesn't list.
fn states(best: &BTreeMap<String, (String, Judged)>, s: &Scope) {
    let called = |n: &str| s.census.contains_key(n);
    let ported = s.census.keys().filter(|n| s.ported.contains(*n)).count();
    let proven = |n: &String, j: &Judged| s.proven.contains(n) && !matches!(j.state, State::Fails | State::Unknown | State::Unbuilt);
    let no_input: BTreeSet<&String> = s.census.keys().filter(|n| s.ported.contains(*n) && !best.contains_key(*n)).collect();
    let oracle_only = no_input.iter().filter(|n| s.proven.contains(**n)).count();
    let calls = |fns: &mut dyn Iterator<Item = &String>| fns.map(|n| s.census.get(n).map_or(0, |c| c.calls)).sum::<u64>();
    println!("\n{:<26} {:>7} {:>14} {:>12}", "fns", "called", "census calls", "not called");
    println!("{:<26} {:>7}", "not ported", s.census.len() - ported);
    println!("{:<26} {:>7}", "ported", ported);
    println!("{:<26} {:>7} {:>14}", "  no input", no_input.len() - oracle_only, calls(&mut no_input.iter().copied().filter(|n| !s.proven.contains(*n))));
    let mut oracle = oracle_only;
    for st in State::ALL.into_iter().rev() {
        let all: Vec<&String> = best.iter().filter(|(n, (_, j))| j.state == st && (s.ported.contains(*n) || !called(n))).map(|(n, _)| n).collect();
        let (held, mine): (Vec<&String>, Vec<&String>) = all.into_iter().partition(|n| st != State::Verified && proven(n, &best[*n].1));
        oracle += held.iter().filter(|n| called(n)).count();
        let (c, other): (Vec<&String>, Vec<&String>) = mine.into_iter().partition(|n| called(n));
        println!("  {:<24} {:>7} {:>14} {:>12}", st.name(), c.len(), calls(&mut c.iter().copied()), other.len());
    }
    println!("  {:<24} {:>7}", "verified by oracle alone", oracle);
    let stray = best.keys().filter(|n| called(n) && !s.ported.contains(*n)).count();
    println!("  (not ported but with a vector: {stray}; `porttags progress` applies the same rules to the tracked set)");
}

/// `--fn`: each vector of one fn that isn't a pass, on both sides.
fn one(f: &str, run: &load::Run, sides: [&BTreeMap<String, Judged>; 2]) -> Result<u8, String> {
    for j in sides.into_iter().filter_map(|s| s.get(f)) {
        println!("{f} ({}): {}; {} of {} vectors pass", j.side, j.state.name(), j.pass, j.vectors);
        for (c, v) in &j.causes {
            println!("  {c} ×{}", v.len());
            for x in v.iter().take(3) {
                println!("    {} {} [{}] {}", x.key, x.src, x.leg, x.text);
            }
        }
    }
    if !sides[0].contains_key(f) {
        println!("{f}: no vector in {}", run.dir.display());
    }
    Ok(0)
}
