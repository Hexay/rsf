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
    /// `None`: a report from before `payload.rs` (no `totals.payload`).
    #[serde(default)]
    pub payload_diffs: Option<u64>,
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
    /// Sends the join-span order rule excused (`det/join_span.rs`): shown so the relaxation never hides.
    #[serde(default)]
    pub det_join_excused: Option<u64>,
    /// The same for the threaded-snapshot rule (`det/threaded.rs`).
    #[serde(default)]
    pub det_threaded_excused: Option<u64>,
    /// report.json's `outside` totals (linked, other, unpaired): printed, judged by nothing.
    #[serde(default)]
    pub outside: Option<[u64; 3]>,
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
        payload_diffs: t["payload"].as_u64(),
        causes,
        sendcounts: crate::sendcounts::Measured::default(),
        det_prefix: r["det"]["prefix"].as_u64(),
        det_frames: r["det"]["frames"].as_u64(),
        det_boot_sim: r["det"]["boot_sim"].as_u64(),
        det_join_excused: r["det"]["join_excused"].as_u64(),
        det_threaded_excused: r["det"]["threaded_excused"].as_u64(),
        outside: r.get("outside").and_then(|o| Some([o["linked"].as_u64()?, o["other"].as_u64()?, o["unpaired"].as_u64()?])),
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
        max_payload_diffs: seeded(None, o.payload_diffs),
        min_det_prefix: o.det_prefix,
        absent: Vec::new(),
        causes: o.causes.clone(),
        accepted: Vec::new(),
        ..Expect::default()
    }
}

/// The metrics with a recorded noise: (name, ceiling, noise, now).
fn noisy(e: &Expect, o: &Outcome) -> [(&'static str, Option<u64>, u64, Option<u64>); 2] {
    [
        ("payload≠", e.max_payload_diffs, e.noise_payload, seeded(e.max_payload_diffs, o.payload_diffs)),
        ("state≠", e.max_state_diffs, e.noise_state, o.state_diffs),
    ]
}

/// `metric`'s number in `o` as judged (`None`: unmeasured or not a noisy metric).
pub fn now_of(e: &Expect, o: &Outcome, metric: &str) -> Option<u64> {
    noisy(e, o).into_iter().find(|n| n.0 == metric).and_then(|n| n.3)
}

/// The safety net's case (WIRE-JUDGE.md § Noise): every WORSE reason is a rise of exactly 1 on a metric with
/// no recorded noise. Those metrics, else empty.
pub fn plus_one(e: &Expect, o: &Outcome, worse: &[String]) -> Vec<&'static str> {
    let rises: Vec<(&'static str, String)> = noisy(e, o)
        .into_iter()
        .filter_map(|(k, max, noise, now)| match (max, now) {
            (Some(m), Some(n)) if noise == 0 && n == m + 1 => Some((k, format!("{k} {n}>{m}"))),
            _ => None,
        })
        .collect();
    if !worse.is_empty() && worse.iter().all(|w| rises.iter().any(|(_, r)| r == w)) {
        rises.into_iter().map(|(k, _)| k).collect()
    } else {
        Vec::new()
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
    let [payload, state] = noisy(e, o);
    for (k, max, noise, now) in [state, payload] {
        optional(k, max, noise, now, &mut worse, &mut better);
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

/// A ceiling that is unchecked (`None`) until the first `--update` measures it, then ratchets like the rest;
/// worse only above ceiling + noise, better only when the ratchet would lower it (to now + noise).
fn optional(k: &str, max: Option<u64>, noise: u64, now: Option<u64>, worse: &mut Vec<String>, better: &mut Vec<String>) {
    match (max, now) {
        (Some(max), Some(now)) if now > max + noise => worse.push(format!("{k} {now}>{max}")),
        (Some(max), Some(now)) if now + noise < max => better.push(format!("{k} {now}<{max}")),
        (Some(_), None) => worse.push(format!("{k} not measured")),
        (None, Some(now)) => better.push(format!("{k} {now} unchecked")),
        _ => {}
    }
}

/// `RSF_PAYLOAD_SEED=0`: an entry without a payload≠ ceiling stays report-only (WIRE-JUDGE.md § payload≠).
fn seeded(max: Option<u64>, now: Option<u64>) -> Option<u64> {
    now.filter(|_| max.is_some() || std::env::var_os("RSF_PAYLOAD_SEED").is_none_or(|v| v != "0"))
}

fn lower(max: Option<u64>, noise: u64, now: Option<u64>) -> Option<u64> {
    match (max, now) {
        (Some(max), Some(now)) => Some(max.min(now + noise)),
        (max, now) => max.or(now),
    }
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
        max_state_diffs: lower(e.max_state_diffs, e.noise_state, o.state_diffs),
        max_payload_diffs: lower(e.max_payload_diffs, e.noise_payload, seeded(e.max_payload_diffs, o.payload_diffs)),
        min_det_prefix: match (e.min_det_prefix, o.det_prefix) {
            (Some(min), Some(now)) => Some(min.max(now)),
            (min, now) => min.or(now),
        },
        absent,
        causes: o.causes.clone(),
        accepted: e.accepted.clone(),
        noise_payload: e.noise_payload,
        noise_state: e.noise_state,
    }
}

/// Ceilings set to the current numbers, causes back dropped from `absent`, `worse` logged with
/// `reason` — for a reviewed change that trades a few regressions for a bigger win.
pub fn accept(e: &Expect, o: &Outcome, reason: &str, worse: &[String]) -> Expect {
    let mut t = tighten(e, o);
    (t.max_differ, t.max_unmapped, t.max_kicked, t.max_unequal_probes) = (o.differ, o.unmapped, o.kicked, o.unequal_probes);
    t.max_state_diffs = o.state_diffs.or(t.max_state_diffs);
    t.max_payload_diffs = seeded(e.max_payload_diffs, o.payload_diffs).or(t.max_payload_diffs);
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
        let excused = |n: Option<u64>, rule: &str| n.filter(|&k| k > 0).map_or(String::new(), |k| format!(", {k} {rule}-order excused"));
        let (join, threaded) = (excused(o.det_join_excused, "join"), excused(o.det_threaded_excused, "threaded"));
        return format!("det prefix {p}/{n}{state}{join}{threaded}, {} causes", o.causes.len());
    }
    let van = if o.kicked_vanilla > 0 { format!(" (+{} as vanilla)", o.kicked_vanilla) } else { String::new() };
    let payload = o.payload_diffs.map_or(String::new(), |n| format!(", {n} payload≠"));
    let outside = o.outside.map_or(String::new(), |[l, o, u]| format!(", outside≠ {l} linked/{o} other (+{u} unpaired)"));
    format!(
        "{}/{} differ, {} unmapped, {} kicked{van}, {} probes≠{state}{payload}, {} causes{outside}",
        o.differ, o.actions, o.unmapped, o.kicked, o.unequal_probes, o.causes.len()
    )
}

#[cfg(test)]
#[path = "outcome_tests.rs"]
mod tests;
