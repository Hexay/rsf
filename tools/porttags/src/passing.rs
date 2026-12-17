//! `porttags progress`'s verified count (docs/net/replay/REGRESS.md § Port progress): a fn is verified when
//! every vector of the body that runs passes and at least one paired a value (`proving`, rsf_vectors::paired),
//! or the oracle batch proved it (verified.rs `ORACLE_PROVEN`) and none of its vectors fails (funnel.rs). The
//! body that runs: the hand port when its status ran any vector, else the emitted body's. Read from per-fn
//! status files (RSF_VECTORS_STATUS shape), never by rerunning: `--status` (default [`baseline`]) and
//! `--emit-status` (default the `.emit.json` beside it).

use std::collections::BTreeSet;
use std::path::PathBuf;

use rsf_vectors::evidence::{Returns, returns};
use serde_json::Value;

use crate::diff;

/// Per-fn status dirs, best first: tools/vector-check.sh's combined one (every crate; `.emit.json` beside it with
/// VECTOR_CHECK_EMIT), then the merge wave's rsf-server-only baseline.
const STATUS_DIRS: [&str; 2] = ["out/vectors-status", "out/vectors-baseline"];
/// First-parent ancestors searched for a status.
const BACK: usize = 50;

/// Which evidence a pass needs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// `proving_old`: before 2026-12-13's return and save rules.
    Old,
    /// `proving` without a constant fn's default return, whatever the fn returned.
    AnyReturn,
    /// `proving`, and the two-outcome rule (rsf_vectors::evidence::returns), as the board counts.
    New,
}

/// What a status file records, by its age.
#[derive(Debug, PartialEq, Eq)]
pub enum Generation {
    /// No `proving`: its passes count as proving.
    PassesOnly,
    /// `proving` under the old rules.
    OldRule,
    /// No returns: the two-outcome rule can't be applied.
    NoReturns,
    Current,
}

pub fn generation(s: &Value) -> Generation {
    let has = |k: &str| s.as_object().is_some_and(|m| m.values().any(|o| o.get(k).is_some()));
    match (has("proving"), has("proving_old")) {
        (_, true) if !has("constant") => Generation::NoReturns,
        (_, true) => Generation::Current,
        (true, false) => Generation::OldRule,
        (false, false) if s.as_object().is_some_and(|m| !m.is_empty()) => Generation::PassesOnly,
        (false, false) => Generation::Current,
    }
}

fn n(o: &Value, k: &str) -> u64 {
    o.get(k).and_then(Value::as_u64).unwrap_or(0)
}

/// Whether a status entry's port has a body for the fn: any outcome but an `unported` skip (rsf_vectors
/// run.rs `UNPORTED`, written only when > 0). A [`Generation::PassesOnly`] status counts a skips-only fn as unported.
fn ran(o: &Value, old: bool) -> bool {
    let skip = if old { 0 } else { n(o, "skip") - n(o, "unported").min(n(o, "skip")) };
    n(o, "pass") + fails(o) + skip > 0
}

/// Fails, those on a record in doubt aside.
fn fails(o: &Value) -> u64 {
    (n(o, "fail") + n(o, "fail_unmodelled")).saturating_sub(n(o, "untrusted_fail"))
}

/// Every vector passed and (when the status records it) the passes are the evidence `rule` asks for.
fn passes(f: &str, o: &Value, rule: Rule) -> bool {
    let key = if rule == Rule::Old && o.get("proving_old").is_some() { "proving_old" } else { "proving" };
    let proving = o.get(key).map_or(n(o, "pass"), |_| n(o, key));
    let constant = if rule == Rule::AnyReturn { n(o, "constant") } else { 0 };
    n(o, "pass") > 0 && fails(o) + n(o, "skip") == 0 && proving > constant && (rule != Rule::New || !one_outcome(f, o))
}

/// The two-outcome rule holds `f` back; never for a status without returns ([`Generation::NoReturns`]).
fn one_outcome(f: &str, o: &Value) -> bool {
    let keys = o.as_object().into_iter().flat_map(|m| m.keys());
    let rets: Vec<Value> = keys.filter_map(|k| serde_json::from_str(k.strip_prefix(rsf_vectors::run::RET)?).ok()).collect();
    o.get("constant").is_some() && returns(f, &rets) == Returns::One
}

/// Each fn's entry for the body that runs: the hand one when it ran, else the emitted body's.
fn running<'a>(hand: &'a Value, emit: Option<&'a Value>) -> impl Iterator<Item = (&'a String, &'a Value)> {
    let old = generation(hand) == Generation::PassesOnly;
    let of = |s: Option<&'a Value>| s.and_then(Value::as_object).into_iter().flatten();
    let hand_ran = move |f: &str| hand.get(f).is_some_and(|o| ran(o, old));
    of(Some(hand)).filter(move |(_, o)| ran(o, old)).chain(of(emit).filter(move |(f, _)| !hand_ran(f)))
}

fn those(hand: &Value, emit: Option<&Value>, keep: impl Fn(&Value) -> bool) -> BTreeSet<String> {
    running(hand, emit).filter(|(_, o)| keep(o)).map(|(f, _)| f.clone()).collect()
}

/// Fns verified by their vectors.
pub fn by_status(hand: &Value, emit: Option<&Value>, rule: Rule) -> BTreeSet<String> {
    running(hand, emit).filter(|(f, o)| passes(f, o, rule)).map(|(f, _)| f.clone()).collect()
}

/// Fns a recorded vector fails, unmodelled or not.
pub fn failing(hand: &Value, emit: Option<&Value>) -> BTreeSet<String> {
    those(hand, emit, |o| fails(o) > 0)
}

/// Fns with a fail-unmodelled vector.
pub fn unmodelled(hand: &Value, emit: Option<&Value>) -> BTreeSet<String> {
    those(hand, emit, |o| n(o, "fail_unmodelled") > 0)
}

/// Fns whose vectors all pass, with nothing but a save change `data/vectors/save-writes.tsv` doesn't list.
pub fn save_unlisted(hand: &Value, emit: Option<&Value>) -> BTreeSet<String> {
    those(hand, emit, |o| fails(o) + n(o, "skip") + n(o, "proving") == 0 && n(o, "save_unlisted") > 0)
}

/// Fns with a vector, whether or not a port runs it.
pub fn seeded(hand: &Value, emit: Option<&Value>) -> BTreeSet<String> {
    [Some(hand), emit].into_iter().flatten().filter_map(Value::as_object).flat_map(|m| m.keys().cloned()).collect()
}

/// Fns with a vector that doesn't skip.
pub fn runnable(hand: &Value, emit: Option<&Value>) -> BTreeSet<String> {
    those(hand, emit, |o| n(o, "pass") + fails(o) > 0)
}

/// Fns whose every vector that runs passes (skips aside).
pub fn unfailing(hand: &Value, emit: Option<&Value>) -> BTreeSet<String> {
    those(hand, emit, |o| n(o, "pass") > 0 && fails(o) == 0)
}

/// The status of `rev` or its nearest first-parent ancestor that has one ([`STATUS_DIRS`] order per commit).
pub fn baseline(rev: &str) -> Option<PathBuf> {
    let shas = diff::git(&["rev-list", "--first-parent", "-n", &BACK.to_string(), rev]).ok()?;
    shas.lines().flat_map(|s| STATUS_DIRS.map(|d| PathBuf::from(format!("{d}/{s}.json")))).find(|p| p.exists())
}

pub fn load(p: &std::path::Path) -> Result<Value, String> {
    serde_json::from_str(&std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?).map_err(|e| format!("{}: {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_body_that_runs_decides() {
        let hand = serde_json::json!({
            "A.all": { "pass": 3, "fail": 0, "skip": 0, "proving": 1 },
            "A.noop": { "pass": 3, "fail": 0, "skip": 0, "proving": 0 },
            "A.skipped": { "pass": 2, "fail": 0, "skip": 1, "proving": 2 },
            "A.failu": { "pass": 2, "fail": 0, "skip": 0, "fail_unmodelled": 1, "proving": 2 },
            "A.only_skips": { "pass": 0, "fail": 0, "skip": 4, "proving": 0 },
            "A.unported": { "pass": 0, "fail": 0, "skip": 2, "proving": 0, "unported": 2 },
        });
        let emit = serde_json::json!({
            "A.unported": { "pass": 2, "fail": 0, "skip": 0, "proving": 2 },
            "A.noop": { "pass": 3, "fail": 0, "skip": 0, "proving": 3 },
            "A.only_skips": { "pass": 4, "fail": 0, "skip": 0, "proving": 4 },
        });
        // a hand body that ran (no-op passes, unbuildable skips) isn't replaced by the emitted one
        assert_eq!(by_status(&hand, Some(&emit), Rule::New), set(&["A.all", "A.unported"]));
        assert_eq!(failing(&hand, Some(&emit)), set(&["A.failu"]));
        assert_eq!(runnable(&hand, Some(&emit)), set(&["A.all", "A.noop", "A.skipped", "A.failu", "A.unported"]));
        assert_eq!(unfailing(&hand, Some(&emit)), set(&["A.all", "A.noop", "A.skipped", "A.unported"]));
        let old = serde_json::json!({ "B.b": { "pass": 2, "fail": 0, "skip": 0 } });
        assert!(generation(&old) == Generation::PassesOnly && by_status(&old, None, Rule::New).contains("B.b"));
    }

    #[test]
    fn old_and_new_rules_count_side_by_side() {
        let s = serde_json::json!({
            "A.drift": { "pass": 2, "fail": 0, "skip": 0, "proving": 0, "proving_old": 2 },
            "A.unlisted": { "pass": 1, "fail": 0, "skip": 0, "proving": 0, "proving_old": 1, "save_unlisted": 1 },
            "A.real": { "pass": 2, "fail": 0, "skip": 0, "proving": 1, "proving_old": 2 },
        });
        assert_eq!(generation(&s), Generation::NoReturns);
        assert_eq!(by_status(&s, None, Rule::New), set(&["A.real"]));
        assert_eq!(by_status(&s, None, Rule::Old).len(), 3);
        assert_eq!(save_unlisted(&s, None), set(&["A.unlisted"]));
    }

    #[test]
    fn a_bool_fn_needs_two_returns_and_a_constant_one() {
        let s = serde_json::json!({
            "BasePlayer.IsGod": { "pass": 2, "fail": 0, "skip": 0, "proving": 2, "proving_old": 2, "constant": 0, "ret=true": 2 },
            "BasePlayer.IsSleeping": { "pass": 2, "fail": 0, "skip": 0, "proving": 1, "proving_old": 1, "constant": 0, "ret=true": 1, "ret=false": 1 },
            "BaseEntity.HasSlot": { "pass": 2, "fail": 0, "skip": 0, "proving": 2, "proving_old": 0, "constant": 2 },
            "BasePlayer.Heal": { "pass": 1, "fail": 0, "skip": 0, "proving": 1, "proving_old": 1, "constant": 0 },
        });
        assert_eq!(generation(&s), Generation::Current);
        assert_eq!(by_status(&s, None, Rule::New), set(&["BasePlayer.IsSleeping", "BaseEntity.HasSlot", "BasePlayer.Heal"]));
        assert_eq!(by_status(&s, None, Rule::AnyReturn), set(&["BasePlayer.IsGod", "BasePlayer.IsSleeping", "BasePlayer.Heal"]));
    }
}
