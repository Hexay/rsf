//! `porttags progress`'s verified count (docs/net/replay/REGRESS.md § Port progress): a fn is verified when
//! every vector of the body that runs passes and at least one paired a value (`proving`, rsf_vectors::paired),
//! or the oracle batch proved it (verified.rs `ORACLE_PROVEN`). The body that runs: the hand port when its
//! status ran any vector, else the emitted body's. Read from per-fn status files (RSF_VECTORS_STATUS shape), never
//! by rerunning: `--status` (default [`baseline`]) and `--emit-status` (default the `.emit.json` beside it).

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::Value;

use crate::diff;

/// Per-fn status dirs, best first: tools/vector-check.sh's combined one (every crate; `.emit.json` beside it with
/// VECTOR_CHECK_EMIT), then the merge wave's rsf-server-only baseline.
const STATUS_DIRS: [&str; 2] = ["out/vectors-status", "out/vectors-baseline"];
/// First-parent ancestors searched for a status.
const BACK: usize = 50;

fn n(o: &Value, k: &str) -> u64 {
    o.get(k).and_then(Value::as_u64).unwrap_or(0)
}

/// Whether a status entry's port has a body for the fn: any outcome but an `unported` skip (rsf_vectors
/// run.rs `UNPORTED`, written only when > 0). An `old` status ([`lacks_proving`]) counts a skips-only fn as unported.
fn ran(o: &Value, old: bool) -> bool {
    let skip = if old { 0 } else { n(o, "skip") - n(o, "unported").min(n(o, "skip")) };
    n(o, "pass") + n(o, "fail") + n(o, "fail_unmodelled") + skip > 0
}

/// Every vector passed and (when the status records it) one paired a value.
fn passes(o: &Value) -> bool {
    let proving = o.get("proving").map_or(n(o, "pass"), |_| n(o, "proving"));
    n(o, "pass") > 0 && n(o, "fail") + n(o, "fail_unmodelled") + n(o, "skip") == 0 && proving > 0
}

/// Fns verified by their vectors: the hand entry when it ran, else the emitted body's.
pub fn by_status(hand: &Value, emit: Option<&Value>) -> BTreeSet<String> {
    let mut fns: BTreeSet<&String> = hand.as_object().into_iter().flat_map(|m| m.keys()).collect();
    fns.extend(emit.and_then(Value::as_object).into_iter().flat_map(|m| m.keys()));
    let old = lacks_proving(hand);
    fns.into_iter()
        .filter(|f| match (hand.get(f.as_str()).filter(|o| ran(o, old)), emit.and_then(|e| e.get(f.as_str()))) {
            (Some(h), _) => passes(h),
            (None, Some(e)) => passes(e),
            (None, None) => false,
        })
        .cloned()
        .collect()
}

/// Whether a status file predates `proving` (its passes then count as proving).
pub fn lacks_proving(s: &Value) -> bool {
    s.as_object().is_some_and(|m| !m.is_empty() && m.values().all(|o| o.get("proving").is_none()))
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
        let got = by_status(&hand, Some(&emit));
        // a hand body that ran (no-op passes, unbuildable skips) isn't replaced by the emitted one
        assert_eq!(got, BTreeSet::from(["A.all".to_owned(), "A.unported".to_owned()]));
        let old = serde_json::json!({ "B.b": { "pass": 2, "fail": 0, "skip": 0 } });
        assert!(lacks_proving(&old) && by_status(&old, None).contains("B.b"));
    }
}
