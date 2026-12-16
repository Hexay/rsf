//! `porttags progress`'s verified set and funnel (docs/net/replay/REGRESS.md § Port progress): ported → with a
//! recorded input → runnable → passing → verified, each also under the rules before 2026-12-13.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde_json::Value;

use crate::passing::{self, Rule};
use crate::progress::{Opts, canonical, census_names};
use crate::vectors::Called;
use crate::{coverage, diff, shared, verified};

type Census = BTreeMap<String, Called>;

/// The status files progress reads: the hand ports', and the emitted bodies' beside it.
pub struct Status {
    hand: Value,
    emit: Option<Value>,
}

pub fn status(o: &Opts) -> Result<Option<Status>, String> {
    let Some(path) = o.status.map(PathBuf::from).or_else(|| passing::baseline(o.rev)) else {
        println!("verified: no status for {} (--status, or out/vectors-baseline/<sha>.json): oracle-proven only", o.rev);
        return Ok(None);
    };
    let emit = o.emit_status.map(PathBuf::from).or_else(|| Some(path.with_extension("emit.json")).filter(|p| p.exists()));
    let hand = passing::load(&path)?;
    let note = match passing::generation(&hand) {
        passing::Generation::PassesOnly => " (written before `proving`: every pass counts as paired)",
        passing::Generation::OldRule => " (written before `proving_old`: the new count still has the old evidence rules)",
        passing::Generation::NoReturns => " (written before the two-outcome rule: not applied)",
        passing::Generation::Current => "",
    };
    println!("verified from {}{note}{}", path.display(), emit.as_ref().map_or(String::new(), |e| format!(" + emit {}", e.display())));
    Ok(Some(Status { emit: emit.as_deref().map(passing::load).transpose()?, hand }))
}

/// Census methods verified: all-pass proving vectors of the body that runs, or oracle-proven and no recorded
/// vector fails. Prints the count under the old rules, and what each rule holds back.
pub fn verified<'a>(o: &Opts, st: Option<&Status>, census: &'a Census, raw_proven: &BTreeSet<String>) -> Result<BTreeSet<&'a String>, String> {
    let names = |s: BTreeSet<String>| {
        let c = canonical(census_names(s), census);
        census.keys().filter(|n| c.contains(*n)).collect::<BTreeSet<&String>>()
    };
    let proven = names(raw_proven.clone());
    let Some(st) = st else { return Ok(proven) };
    let emit = st.emit.as_ref();
    let old: BTreeSet<&String> = names(passing::by_status(&st.hand, emit, Rule::Old)).union(&proven).copied().collect();
    let by = names(passing::by_status(&st.hand, emit, Rule::New));
    let contested = names(passing::failing(&st.hand, emit));
    let sound: BTreeSet<&String> = proven.difference(&contested).copied().collect();
    let new: BTreeSet<&String> = by.union(&sound).copied().collect();
    let any: BTreeSet<&String> = names(passing::by_status(&st.hand, emit, Rule::AnyReturn)).union(&sound).copied().collect();
    println!("verified {} (before the two-outcome rule {}; old rules {}: any save change, any return, oracle over a failing vector)", new.len(), any.len(), old.len());
    print_list("no longer verified", &old.difference(&new).copied().collect());
    print_list("one outcome: a bool or enum fn that only returned one of its values (not counted)", &any.difference(&new).copied().collect());
    print_list("constant: the whole IL body is a return the vector matched (counted)", &new.difference(&any).copied().collect());
    let open = names(unexplained(o.rev, &st.hand, emit)?);
    let held: BTreeSet<&String> = proven.intersection(&contested).copied().collect();
    print_list("oracle-proven, a recorded vector fails for a limit known.txt explains (not counted)", &held.difference(&open).copied().collect());
    print_list("oracle-proven, a recorded vector fails unexplained (not counted)", &held.intersection(&open).copied().collect());
    print_list("only a save change data/vectors/save-writes.tsv doesn't list (not counted)", &names(passing::save_unlisted(&st.hand, emit)).difference(&new).copied().collect());
    Ok(new)
}

fn print_list(what: &str, fns: &BTreeSet<&String>) {
    if !fns.is_empty() {
        println!("  {what}: {}: {}", fns.len(), fns.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
    }
}

/// Failing fns whose fail no known.txt line explains: a fail-unmodelled (never listed), or a line not yet triaged.
fn unexplained(rev: &str, hand: &Value, emit: Option<&Value>) -> Result<BTreeSet<String>, String> {
    let known = diff::git(&["grep", "-h", "-e", "", rev, "--", ":(glob)data/vectors/server/**/known.txt"])?;
    let unmodelled = passing::unmodelled(hand, emit);
    Ok(passing::failing(hand, emit)
        .into_iter()
        .filter(|f| {
            let mut lines = known.lines().filter(|l| l.split_whitespace().next() == Some(f)).peekable();
            unmodelled.contains(f) || lines.peek().is_none() || lines.any(|l| l.contains("not yet triaged"))
        })
        .collect())
}

/// The funnel's stages a history row keeps.
pub struct Counts {
    pub with_input: usize,
    pub passing: usize,
}

/// `--history FILE`: [`append_history_and_list`] when the funnel ran (a status file exists for the rev).
pub fn record_if_asked(o: &Opts, c: Option<Counts>, verified: &BTreeSet<&String>, proven: usize) -> Result<(), String> {
    match (o.history, c) {
        (Some(h), Some(c)) => append_history_and_list(h, o.rev, verified, &c, proven),
        (Some(_), None) => Err(format!("--history: no vector status for {}, nothing appended", o.rev)),
        _ => Ok(()),
    }
}

/// Appends `date sha verified passing with_input oracle_proven` to `path` (a header first when new) and writes the
/// verified names to `<path's dir>/verified/<sha>.txt`, so a later row's drops are a diff (docs/oracle/BATCH.md § Trend).
pub fn append_history_and_list(path: &str, rev: &str, verified: &BTreeSet<&String>, c: &Counts, proven: usize) -> Result<(), String> {
    use std::io::Write;
    let sha = diff::git(&["rev-parse", "--short=12", rev])?.trim().to_owned();
    let p = std::path::Path::new(path);
    let dir = p.parent().unwrap_or(std::path::Path::new(".")).join("verified");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let names: String = verified.iter().map(|n| format!("{n}\n")).collect();
    std::fs::write(dir.join(format!("{sha}.txt")), names).map_err(|e| format!("{}: {e}", dir.display()))?;
    let new = !p.exists();
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(p).map_err(|e| format!("{path}: {e}"))?;
    let date = diff::git(&["log", "-1", "--format=%cI", &sha])?.trim().to_owned();
    if new {
        writeln!(f, "date\tcommit\tverified\tpassing_vector_fns\tfns_with_inputs\toracle_proven").map_err(|e| e.to_string())?;
    }
    writeln!(f, "{date}\t{sha}\t{}\t{}\t{}\t{proven}", verified.len(), c.passing, c.with_input).map_err(|e| format!("{path}: {e}"))?;
    println!("history: appended {sha} to {path}");
    Ok(())
}

/// Ported census methods at each stage. `replay` (a regress replay ran it) is beside them, never evidence.
pub fn print(o: &Opts, st: Option<&Status>, census: &Census, ported: &BTreeSet<&String>, verified: &BTreeSet<&String>) -> Result<Option<Counts>, String> {
    let Some(st) = st else { return Ok(None) };
    let emit = st.emit.as_ref();
    let count = |s: BTreeSet<String>| {
        let c = canonical(census_names(s), census);
        ported.iter().filter(|n| c.contains(**n)).count()
    };
    let mut seeded = verified::vectors_at(o.rev)?;
    seeded.extend(passing::seeded(&st.hand, emit));
    let hits = coverage::load(o.coverage, o.rev)?.hits;
    let replay: BTreeSet<String> = hits.difference(&shared::suspect_tags(Some(o.rev))?).cloned().collect();
    let by = canonical(census_names(passing::by_status(&st.hand, emit, Rule::New)), census);
    let oracle_only = verified.iter().filter(|n| !by.contains(**n)).count();
    println!("\nfunnel ({} called)", census.len());
    println!("  {:<46} {:>6}", "ported", ported.len());
    let c = Counts { with_input: count(seeded), passing: count(passing::unfailing(&st.hand, emit)) };
    println!("  {:<46} {:>6}", "with a recorded input", c.with_input);
    println!("  {:<46} {:>6}", "runnable (a vector doesn't skip)", count(passing::runnable(&st.hand, emit)));
    println!("  {:<46} {:>6}", "passing (every vector that runs)", c.passing);
    println!("  {:<46} {:>6}   ({oracle_only} by the oracle batch alone)", "verified (no skip, proving; or oracle-proven)", verified.len());
    println!("  {:<46} {:>6}", "beside it: hit in a regress replay, no proof", count(replay));
    Ok(Some(c))
}
