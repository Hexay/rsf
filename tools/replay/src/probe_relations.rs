//! Vanilla's `RelationshipUpdateQueue` runs from `probe.jsonl` for a capture without ClockTap
//! `relations` (`rsf.pins` `clock_ticks.relation_probes`; ours: rsf-server clocks::relation_runs).
//! The queue's phase is its realtime budget's, which no save seeds.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::clock_ticks::ClockTicks;
use crate::probes::{Rec, f32_of};

const FN: &str = "RelationshipManager.UpdateAcquaintancesFor";

/// Sets `relation_probes` on `ct` when its capture has no ClockTap `relations` (ClockTap wins).
pub fn pin(ct: &mut ClockTicks<'_>, recs: Option<&[Rec]>, origin: f64) {
    let Some(recs) = recs else { return };
    if ct.kind("relations").is_null()
        && let Some(r) = runs(recs, origin)
    {
        ct.set("relation_probes", r);
    }
}

/// Per SteamID, `[pins'-clock time, deltaSeconds bits]` of each run from the window's opening;
/// `None` when the fn was not probed or a cap dropped runs.
fn runs(recs: &[Rec], origin: f64) -> Option<Value> {
    let calls: Vec<&Rec> = recs.iter().filter(|r| r.f == FN).collect();
    if calls.is_empty() || calls.iter().any(|r| r.capped) {
        return None;
    }
    let mut out: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for r in calls.into_iter().filter(|r| r.t >= origin && r.depth == 0) {
        let (Some(user), Some(dt)) = (r.user, r.v.get("deltaSeconds").and_then(f32_of)) else { continue };
        out.entry(user.to_string()).or_default().push(json!([r.t - origin, dt.to_bits()]));
    }
    (!out.is_empty()).then(|| json!(out))
}
