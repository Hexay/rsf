//! A window replay's numbers (its multi report.json) against an entry's expectations.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::entry::Expect;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub actions: u64,
    pub differ: u64,
    pub unmapped: u64,
    /// Ours' kicks vanilla's window did not have (`kicks.rs`); `max_kicked` ratchets on this.
    pub kicked: u64,
    /// Ours' kicks paired with one of vanilla's in-window kicks (not counted in `kicked`).
    #[serde(default)]
    pub kicked_vanilla: u64,
    pub unequal_probes: u64,
    /// `None`: the report has no `state` section (no end saves).
    pub state_diffs: Option<u64>,
    pub causes: Vec<String>,
    /// Per-entity send-count gaps, judged against `sendcount::KNOWN` (`sendcount.rs`).
    #[serde(default)]
    pub sendcounts: crate::sendcounts::Measured,
    /// A det entry's exact prefix (frames before the first divergence) and frame count (`crate::det`).
    #[serde(default)]
    pub det_prefix: Option<u64>,
    #[serde(default)]
    pub det_frames: Option<u64>,
    /// Ours' boot draws no pin covered (`gen: sim`): det-summary fails on any (`crate::det` boot.rs).
    #[serde(default)]
    pub det_boot_sim: Option<u64>,
}

/// `<kind> @ <target>: <reason>` (digits already masked by `causes.rs`).
pub fn cause_key(c: &Value) -> String {
    let s = |k: &str| c[k].as_str().unwrap_or("-").to_owned();
    format!("{} @ {}: {}", s("kind"), s("target"), s("reason"))
}

pub fn from_report(r: &Value) -> Outcome {
    let t = &r["totals"];
    let n = |v: &Value| v.as_u64().unwrap_or(0);
    let list = |v: &Value| v.as_array().map_or(&[][..], Vec::as_slice).to_vec();
    let mut causes: Vec<String> = list(&r["causes"]).iter().chain(list(&r["console"]["causes"]).iter()).map(cause_key).collect();
    causes.sort();
    causes.dedup();
    Outcome {
        actions: n(&t["actions"]),
        differ: n(&t["differ"]),
        unmapped: n(&t["unmapped"]),
        kicked: n(&t["kicked"]),
        kicked_vanilla: 0,
        unequal_probes: n(&r["probes"]["totals"]["unequal"]),
        state_diffs: r["state"]["totals"]["differences"].as_u64(),
        causes,
        sendcounts: crate::sendcounts::Measured::default(),
        det_prefix: r["det"]["prefix"].as_u64(),
        det_frames: r["det"]["frames"].as_u64(),
        det_boot_sim: r["det"]["boot_sim"].as_u64(),
    }
}

/// [`from_report`] with ours' kicks paired against `vanilla`'s in-window kicks.
pub fn load(report: &Path, vanilla: &[super::kicks::Kick]) -> Result<Outcome, String> {
    let s = std::fs::read_to_string(report).map_err(|e| format!("{}: {e}", report.display()))?;
    let v: Value = serde_json::from_str(&s).map_err(|e| format!("{}: {e}", report.display()))?;
    let mut o = from_report(&v);
    let paired = super::kicks::matched(&super::kicks::ours(&v), vanilla) as u64;
    o.kicked = o.kicked.saturating_sub(paired);
    o.kicked_vanilla = paired;
    Ok(o)
}

/// The current numbers as expectations (a fresh pin).
pub fn baseline(o: &Outcome) -> Expect {
    Expect {
        max_differ: o.differ,
        max_unmapped: o.unmapped,
        max_kicked: o.kicked,
        max_unequal_probes: o.unequal_probes,
        max_state_diffs: o.state_diffs,
        min_det_prefix: o.det_prefix,
        absent: Vec::new(),
        causes: o.causes.clone(),
        accepted: Vec::new(),
    }
}

fn metrics(e: &Expect, o: &Outcome) -> [(&'static str, u64, u64); 4] {
    [
        ("differ", o.differ, e.max_differ),
        ("unmapped", o.unmapped, e.max_unmapped),
        ("kicked", o.kicked, e.max_kicked),
        ("probes≠", o.unequal_probes, e.max_unequal_probes),
    ]
}

/// What got worse (empty = pass) and what got better (tighten with `--update`).
pub fn judge(e: &Expect, o: &Outcome) -> (Vec<String>, Vec<String>) {
    if e.min_det_prefix.is_some() {
        return judge_det(e, o);
    }
    let (mut worse, mut better) = (Vec::new(), Vec::new());
    for (k, now, max) in metrics(e, o) {
        if now > max {
            worse.push(format!("{k} {now}>{max}"));
        } else if now < max {
            better.push(format!("{k} {now}<{max}"));
        }
    }
    match (e.max_state_diffs, o.state_diffs) {
        (Some(max), Some(now)) if now > max => worse.push(format!("state≠ {now}>{max}")),
        (Some(max), Some(now)) if now < max => better.push(format!("state≠ {now}<{max}")),
        (Some(_), None) => worse.push("state≠ not measured (end saves gone?)".into()),
        (None, Some(now)) => better.push(format!("state≠ {now} unchecked")),
        _ => {}
    }
    match (e.min_det_prefix, o.det_prefix) {
        (Some(min), Some(now)) if now < min => worse.push(format!("prefix {now}<{min}")),
        (Some(min), Some(now)) if now > min => better.push(format!("prefix {now}>{min}")),
        (Some(_), None) => worse.push("prefix not measured".into()),
        _ => {}
    }
    for a in &e.absent {
        if let Some(c) = o.causes.iter().find(|c| c.contains(a.as_str())) {
            worse.push(format!("cause back: {c}"));
        }
    }
    let gone = e.causes.iter().filter(|c| !o.causes.contains(c)).count();
    if gone > 0 {
        better.push(format!("{gone} cause(s) gone"));
    }
    (worse, better)
}

/// A det entry gates on one monotone number: its exact prefix may not shrink. A correct upstream
/// fix can raise state diffs or bring a cause back (the next divergence surfaces), so those are
/// reported, never worse (docs/net/replay/DET.md § Judge).
fn judge_det(e: &Expect, o: &Outcome) -> (Vec<String>, Vec<String>) {
    let (mut worse, mut better) = (Vec::new(), Vec::new());
    match (e.min_det_prefix, o.det_prefix) {
        (Some(min), Some(now)) if now < min => worse.push(format!("prefix {now}<{min}")),
        (Some(min), Some(now)) if now > min => better.push(format!("prefix {now}>{min}")),
        (Some(_), None) => worse.push("prefix not measured".into()),
        _ => {}
    }
    if let (Some(max), Some(now)) = (e.max_state_diffs, o.state_diffs)
        && now < max
    {
        better.push(format!("state≠ {now}<{max}"));
    }
    (worse, better)
}

/// Ceilings lowered to the current numbers; causes gone since the last update join `absent`.
pub fn tighten(e: &Expect, o: &Outcome) -> Expect {
    let mut absent = e.absent.clone();
    for c in e.causes.iter().filter(|c| !o.causes.contains(c)) {
        if !absent.contains(c) {
            absent.push(c.clone());
        }
    }
    Expect {
        max_differ: e.max_differ.min(o.differ),
        max_unmapped: e.max_unmapped.min(o.unmapped),
        max_kicked: e.max_kicked.min(o.kicked),
        max_unequal_probes: e.max_unequal_probes.min(o.unequal_probes),
        max_state_diffs: match (e.max_state_diffs, o.state_diffs) {
            (Some(max), Some(now)) => Some(max.min(now)),
            (max, now) => max.or(now),
        },
        min_det_prefix: match (e.min_det_prefix, o.det_prefix) {
            (Some(min), Some(now)) => Some(min.max(now)),
            (min, now) => min.or(now),
        },
        absent,
        causes: o.causes.clone(),
        accepted: e.accepted.clone(),
    }
}

/// Ceilings set to the current numbers, causes back dropped from `absent`, `worse` logged with
/// `reason` — for a reviewed change that trades a few regressions for a bigger win.
pub fn accept(e: &Expect, o: &Outcome, reason: &str, worse: &[String]) -> Expect {
    let mut t = tighten(e, o);
    (t.max_differ, t.max_unmapped, t.max_kicked, t.max_unequal_probes) = (o.differ, o.unmapped, o.kicked, o.unequal_probes);
    t.max_state_diffs = o.state_diffs.or(t.max_state_diffs);
    t.min_det_prefix = o.det_prefix.or(t.min_det_prefix);
    t.absent.retain(|a| !o.causes.iter().any(|c| c.contains(a.as_str())));
    if !worse.is_empty() {
        t.accepted.push(format!("{reason} — let through: {}", worse.join("; ")));
    }
    t
}

pub fn summary(o: &Outcome) -> String {
    let state = o.state_diffs.map_or(String::new(), |n| format!(", {n} state≠"));
    if let (Some(p), Some(n)) = (o.det_prefix, o.det_frames) {
        let state = o.state_diffs.map_or(String::new(), |n| format!(", {n} state≠"));
        return format!("det prefix {p}/{n}{state}, {} causes", o.causes.len());
    }
    let van = if o.kicked_vanilla > 0 { format!(" (+{} as vanilla)", o.kicked_vanilla) } else { String::new() };
    format!(
        "{}/{} differ, {} unmapped, {} kicked{van}, {} probes≠{state}, {} causes",
        o.differ, o.actions, o.unmapped, o.kicked, o.unequal_probes, o.causes.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(differ: u64, causes: &[&str]) -> Outcome {
        Outcome { actions: 10, differ, causes: causes.iter().map(|s| (*s).to_owned()).collect(), ..Outcome::default() }
    }

    #[test]
    fn ratchet_only_tightens_and_remembers_fixed_causes() {
        let e = baseline(&out(3, &["a @ -: x", "b @ -: y"]));
        let better = out(2, &["b @ -: y"]);
        assert!(judge(&e, &better).0.is_empty());
        let t = tighten(&e, &better);
        assert_eq!((t.max_differ, t.absent.clone()), (2, vec!["a @ -: x".to_owned()]));
        assert_eq!(tighten(&t, &out(5, &[])).max_differ, 2);
        let (worse, _) = judge(&t, &out(3, &["a @ -: x"]));
        assert_eq!(worse, ["differ 3>2", "cause back: a @ -: x"]);
    }

    #[test]
    fn a_det_entry_gates_only_on_its_prefix_shrinking() {
        let det = |prefix: u64, state: u64, causes: &[&str]| Outcome { det_prefix: Some(prefix), state_diffs: Some(state), ..out(0, causes) };
        let mut e = baseline(&det(40, 100, &["det @ draws: x"]));
        e.absent.push("det @ spawns: y".into());
        // the next divergence surfaced: more state diffs, an old cause back, prefix up: not worse
        let (worse, better) = judge(&e, &det(55, 300, &["det @ spawns: y"]));
        assert!(worse.is_empty(), "{worse:?}");
        assert_eq!(better, ["prefix 55>40"]);
        assert_eq!(judge(&e, &det(39, 10, &[])).0, ["prefix 39<40"]);
    }

    #[test]
    fn accept_resets_to_now_and_logs_what_it_let_through() {
        let mut e = baseline(&out(3, &["a @ -: x"]));
        e.absent.push("b @ -: y".into());
        let now = out(4, &["b @ -: y"]);
        let (worse, _) = judge(&e, &now);
        let t = accept(&e, &now, "crates pair more actions", &worse);
        assert!(judge(&t, &now).0.is_empty());
        assert_eq!((t.max_differ, t.absent.clone()), (4, vec!["a @ -: x".to_owned()]));
        assert_eq!(t.accepted, ["crates pair more actions — let through: differ 4>3; cause back: b @ -: y"]);
    }

    #[test]
    fn state_ceiling_is_unchecked_until_measured_then_ratchets() {
        let old = baseline(&out(3, &[]));
        assert_eq!(old.max_state_diffs, None);
        let measured = Outcome { state_diffs: Some(9), ..out(3, &[]) };
        assert!(judge(&old, &measured).0.is_empty(), "an old pin keeps passing");
        let t = tighten(&old, &measured);
        assert_eq!(t.max_state_diffs, Some(9));
        assert_eq!(tighten(&t, &Outcome { state_diffs: Some(12), ..out(3, &[]) }).max_state_diffs, Some(9));
        assert_eq!(judge(&t, &Outcome { state_diffs: Some(10), ..out(3, &[]) }).0, ["state≠ 10>9"]);
        assert_eq!(judge(&t, &out(3, &[])).0.len(), 1, "a pinned ceiling needs the measurement");
        let r = serde_json::json!({"totals": {}, "state": {"totals": {"differences": 4}}});
        assert_eq!(from_report(&r).state_diffs, Some(4));
    }

    #[test]
    fn report_numbers_and_cause_keys() {
        let r = serde_json::json!({
            "totals": {"actions": 7, "differ": 2, "unmapped": 1, "kicked": 0},
            "probes": {"totals": {"unequal": 4}},
            "causes": [{"kind": "rpc fire missing rpc x", "target": "mortar.entity", "reason": "-", "count": 2}],
        });
        let o = from_report(&r);
        assert_eq!((o.actions, o.differ, o.unmapped, o.unequal_probes), (7, 2, 1, 4));
        assert_eq!(o.causes, ["rpc fire missing rpc x @ mortar.entity: -"]);
    }
}
