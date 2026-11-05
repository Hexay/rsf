//! When vanilla's time-sliced terrain check (`AntiHack.ValidateAgainstTerrain`) ran for each
//! player: `rsf.pins` `clock_ticks.terrain_checks` (rsf_server::clocks::terrain_check_due). Vanilla checks
//! a player on frames where `Time.frameCount % terrain_timeslice == netId % terrain_timeslice`;
//! neither its frame count nor (for players who join in the window) its net id is ours, so a
//! replay checks on vanilla's frames instead.
//!
//! Sources, first found: ClockTap's `terrain` records (one per due player per frame, before
//! `ShouldIgnore`: exact); else vanilla's probes (`terrain_gate_fit`: every non-ignored check
//! calls `AntiHack.TestInsideTerrain`, but only some carry their player); else none (ours keeps
//! its own frame phase).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::clock_ticks;
use crate::probes;
use crate::terrain_gate_fit::{Call, fit};

/// `{userid: [t, …]}`, pins' clock seconds (`origin`: its unix start), ascending.
pub fn checks(clocks: &[clock_ticks::Rec], probes: Option<&[probes::Rec]>, origin: f64) -> BTreeMap<String, Vec<f64>> {
    let mut out: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for r in clocks.iter().filter(|r| r.clock == "terrain") {
        if let Some(user) = r.user {
            out.entry(user.to_string()).or_default().push(r.t - origin);
        }
    }
    if out.is_empty()
        && let Some(recs) = probes
    {
        out = from_probes(recs, origin);
    }
    for v in out.values_mut() {
        v.sort_by(f64::total_cmp);
    }
    out
}

const SHOULD_IGNORE: &str = "AntiHack.ShouldIgnore";

/// The gate's checks off the probes: each top-level `TestInsideTerrain(pos)`; one directly after
/// a top-level `ShouldIgnore(ply) == false` (its own seq − 1, or − 2 past `UsedAdminCheat`) is
/// that player's. The rest are attributed by `fit`.
fn from_probes(recs: &[probes::Rec], origin: f64) -> BTreeMap<String, Vec<f64>> {
    let ignores: BTreeMap<u64, &probes::Rec> =
        recs.iter().filter(|r| r.f == SHOULD_IGNORE && r.depth == 0 && r.v.get("ret") == Some(&Value::Bool(false))).map(|r| (r.seq, r)).collect();
    let mut users: BTreeMap<u64, u64> = BTreeMap::new();
    let mut calls = Vec::new();
    for r in recs.iter().filter(|r| r.f == "AntiHack.TestInsideTerrain" && r.depth == 0) {
        let Some(pos) = r.v.get("pos").and_then(vec3) else { continue };
        let by = [1, 2].iter().find_map(|d| ignores.get(&r.seq.checked_sub(*d)?));
        let ply = by.and_then(|s| {
            let ply = s.v.get("ply")?.as_u64()?;
            users.insert(ply, s.user?);
            Some(ply)
        });
        calls.push(Call { t: r.t, pos, ply });
    }
    let mut out: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for (call, ply) in calls.iter().zip(fit(&calls)) {
        if let Some(user) = ply.and_then(|p| users.get(&p)) {
            out.entry(user.to_string()).or_default().push(call.t - origin);
        }
    }
    out
}

fn vec3(v: &Value) -> Option<[f32; 3]> {
    let a = v.as_array()?;
    let f = |i: usize| -> Option<f32> {
        let hex = a.get(i)?.as_str()?.strip_prefix("0x")?;
        u32::from_str_radix(hex, 16).ok().map(f32::from_bits)
    };
    Some([f(0)?, f(1)?, f(2)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(line: &str) -> Result<probes::Rec, String> {
        serde_json::from_str(line).map_err(|e| e.to_string())
    }

    #[test]
    fn clocktap_records_win_and_probe_checks_follow_their_should_ignore() -> Result<(), String> {
        let tap = clock_ticks::Rec { t: 101.0, clock: "terrain".into(), user: Some(42), ..Default::default() };
        assert_eq!(checks(&[tap], None, 100.0)["42"], vec![1.0]);
        let recs = [
            rec(r#"{"t":100.5,"seq":10,"fn":"AntiHack.ShouldIgnore","user":42,"v":{"ply":64,"ret":false}}"#)?,
            rec(r#"{"t":100.5,"seq":11,"fn":"BasePlayer.UsedAdminCheat","depth":1,"user":42,"v":{"ret":false}}"#)?,
            rec(r#"{"t":100.5,"seq":12,"fn":"AntiHack.TestInsideTerrain","v":{"pos":["0x0","0x0","0x0"],"ret":false}}"#)?,
            rec(r#"{"t":100.6,"seq":20,"fn":"AntiHack.ShouldIgnore","user":43,"v":{"ply":65,"ret":true}}"#)?,
        ];
        let out = checks(&[], Some(&recs), 100.0);
        assert_eq!(out.len(), 1, "an ignored player has no check");
        assert_eq!(out["42"], vec![0.5]);
        assert!(checks(&[], None, 0.0).is_empty(), "no source: ours keeps its own phase");
        Ok(())
    }
}
