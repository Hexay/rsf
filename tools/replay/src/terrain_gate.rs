//! When vanilla's time-sliced terrain check (`AntiHack.ValidateAgainstTerrain`) ran for each
//! player: `rsf.pins` `clock_ticks.terrain_checks` (rsf_server::clocks::terrain_check_due). Vanilla checks
//! a player on frames where `Time.frameCount % terrain_timeslice == netId % terrain_timeslice`;
//! neither its frame count nor (for players who join in the window) its net id is ours, so a
//! replay checks on vanilla's frames instead.
//!
//! Sources, first found: ClockTap's `terrain` records (one per due player per frame, before
//! `ShouldIgnore`: exact); else vanilla's probes (`terrain_gate_fit`: every non-ignored check
//! calls `AntiHack.TestInsideTerrain`, but only some carry their player; of the ignored ones only
//! a connection's first, `ignored_first`); else none (ours keeps
//! its own frame phase). A saved drone makes the same call every fixed step (`drones`): not a check.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use capdiff::names::Names;
use rsf_proto::generated::protobuf::Entity;
use serde_json::Value;

use crate::clock_ticks;
use crate::probes;
use crate::terrain_gate_fit::{Call, fit};

/// A position's f32 bits.
type Bits = [u32; 3];

/// Where the save's drones stand: `Drone.FixedUpdate` calls `TestInsideTerrain(transform.position)`.
// TODO(exact): a drone that moves off its saved pose is still taken for a player's check.
pub fn drones(entities: &[Entity], names: &Names) -> HashSet<Bits> {
    let id = names.id_of(DRONE);
    entities
        .iter()
        .filter(|e| id.is_some() && e.base_networkable.as_ref().map(|n| n.prefab_id) == id)
        .filter_map(|e| e.base_entity.as_ref().map(|b| [b.pos.x, b.pos.y, b.pos.z].map(f32::to_bits)))
        .collect()
}

/// `{userid: [t, …]}`, pins' clock seconds (`origin`: its unix start), ascending.
pub fn checks(clocks: &[clock_ticks::Rec], probes: Option<&[probes::Rec]>, drones: &HashSet<Bits>, origin: f64) -> BTreeMap<String, Vec<f64>> {
    let mut out: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for r in clocks.iter().filter(|r| r.clock == "terrain") {
        if let Some(user) = r.user {
            out.entry(user.to_string()).or_default().push(r.t - origin);
        }
    }
    if out.is_empty()
        && let Some(recs) = probes
    {
        out = from_probes(recs, drones, origin);
    }
    for v in out.values_mut() {
        v.sort_by(f64::total_cmp);
    }
    out
}

/// `{userid: [Time.time, …]}` of ClockTap's `terrain` records (the checks' frames), ascending;
/// empty for probe-derived checks.
pub fn frames(clocks: &[clock_ticks::Rec]) -> BTreeMap<String, Vec<f32>> {
    let mut out: BTreeMap<String, Vec<f32>> = BTreeMap::new();
    for r in clocks.iter().filter(|r| r.clock == "terrain") {
        if let (Some(user), Some(tt)) = (r.user, r.tt) {
            out.entry(user.to_string()).or_default().push(f32::from_bits(tt));
        }
    }
    for v in out.values_mut() {
        v.sort_by(f32::total_cmp);
    }
    out
}

const SHOULD_IGNORE: &str = "AntiHack.ShouldIgnore";
const DRONE: &str = "assets/prefabs/deployable/drone/drone.deployed.prefab";

/// `AntiHackType.InsideTerrain`.
const INSIDE_TERRAIN: u64 = 10;

/// The gate's checks off the probes: each top-level `TestInsideTerrain(pos)`; one directly after
/// a top-level `ShouldIgnore(ply) == false` (its own seq − 1, or − 2 past `UsedAdminCheat`), or
/// a hit directly before its `AddViolation(ply, InsideTerrain)` (seq + 1), is that player's.
/// The rest are attributed by `fit`. Plus each connection's `ignored_first`.
fn from_probes(recs: &[probes::Rec], drones: &HashSet<Bits>, origin: f64) -> BTreeMap<String, Vec<f64>> {
    let top = |f: &str, r: &probes::Rec| r.f == f && r.depth == 0;
    let ignores: BTreeMap<u64, &probes::Rec> =
        recs.iter().filter(|r| top(SHOULD_IGNORE, r) && r.v.get("ret") == Some(&Value::Bool(false))).map(|r| (r.seq, r)).collect();
    let violations: BTreeMap<u64, &probes::Rec> = recs
        .iter()
        .filter(|r| top("AntiHack.AddViolation", r) && r.v.get("type").and_then(Value::as_u64) == Some(INSIDE_TERRAIN))
        .map(|r| (r.seq, r))
        .collect();
    let mut users: BTreeMap<u64, u64> = BTreeMap::new();
    let mut calls = Vec::new();
    for r in recs.iter().filter(|r| top("AntiHack.TestInsideTerrain", r)) {
        let Some(pos) = r.v.get("pos").and_then(vec3).filter(|p| !drones.contains(&p.map(f32::to_bits))) else { continue };
        let by = [1, 2].iter().find_map(|d| ignores.get(&r.seq.checked_sub(*d)?)).or_else(|| violations.get(&(r.seq + 1)));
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
    if !out.is_empty() {
        for (user, t) in ignored_first(recs) {
            out.entry(user.to_string()).or_default().push(t - origin);
        }
    }
    out
}

/// `(userid, t)` of each connection's first `ShouldIgnore` where the terrain check made it and it
/// said true: that call starts an admin's exemption (`LastAdminCheatTime`, which
/// `OnPlayerAddedToCache` clears). Later ignored ones are not told from `ValidateMoves`', which is
/// top-level too but needs a tick, whose own call is nested.
fn ignored_first(recs: &[probes::Rec]) -> Vec<(u64, f64)> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for r in recs.iter().filter(|r| !r.capped) {
        let ply = match r.f.as_str() {
            "AntiHack.OnPlayerAddedToCache" => {
                if let Some(p) = r.v.get("player").and_then(Value::as_u64) {
                    seen.remove(&p);
                }
                None
            }
            SHOULD_IGNORE => r.v.get("ply").and_then(Value::as_u64),
            // The cap may have hidden the tick's own call.
            "BasePlayer.UpdatePositionFromTick" => r.ent,
            _ => None,
        };
        if ply.is_some_and(|p| seen.insert(p))
            && r.f == SHOULD_IGNORE
            && r.depth == 0
            && r.v.get("ret") == Some(&Value::Bool(true))
            && let Some(user) = r.user
        {
            out.push((user, r.t));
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

    fn checks(clocks: &[clock_ticks::Rec], probes: Option<&[probes::Rec]>, origin: f64) -> BTreeMap<String, Vec<f64>> {
        super::checks(clocks, probes, &HashSet::new(), origin)
    }

    #[test]
    fn a_drones_own_call_is_no_players_check() -> Result<(), String> {
        let recs = [
            rec(r#"{"t":100.25,"seq":10,"fn":"AntiHack.ShouldIgnore","user":42,"v":{"ply":62,"ret":false}}"#)?,
            rec(r#"{"t":100.25,"seq":12,"fn":"AntiHack.TestInsideTerrain","v":{"pos":["0x0","0x0","0x0"],"ret":false}}"#)?,
            rec(r#"{"t":100.31,"seq":20,"fn":"AntiHack.TestInsideTerrain","v":{"pos":["0x3f800000","0x40000000","0x0"],"ret":false}}"#)?,
            rec(r#"{"t":100.5,"seq":30,"fn":"AntiHack.TestInsideTerrain","v":{"pos":["0x0","0x0","0x0"],"ret":false}}"#)?,
        ];
        assert_eq!(checks(&[], Some(&recs), 100.0)["42"].len(), 3);
        let at = HashSet::from([[1.0f32, 2.0, 0.0].map(f32::to_bits)]);
        assert_eq!(super::checks(&[], Some(&recs), &at, 100.0)["42"], vec![0.25, 0.5]);
        Ok(())
    }

    #[test]
    fn clocktap_records_win_and_probe_checks_follow_their_should_ignore() -> Result<(), String> {
        let tap = clock_ticks::Rec { t: 101.0, tt: Some(2.5f32.to_bits()), clock: "terrain".into(), user: Some(42), ..Default::default() };
        assert_eq!(frames(std::slice::from_ref(&tap))["42"], vec![2.5]);
        assert_eq!(checks(&[tap], None, 100.0)["42"], vec![1.0]);
        let recs = [
            rec(r#"{"t":100.5,"seq":10,"fn":"AntiHack.ShouldIgnore","user":42,"v":{"ply":64,"ret":false}}"#)?,
            rec(r#"{"t":100.5,"seq":11,"fn":"BasePlayer.UsedAdminCheat","depth":1,"user":42,"v":{"ret":false}}"#)?,
            rec(r#"{"t":100.5,"seq":12,"fn":"AntiHack.TestInsideTerrain","v":{"pos":["0x0","0x0","0x0"],"ret":false}}"#)?,
            rec(r#"{"t":100.6,"seq":20,"fn":"AntiHack.ShouldIgnore","user":43,"v":{"ply":65,"ret":true}}"#)?,
            rec(r#"{"t":100.7,"seq":30,"fn":"AntiHack.ShouldIgnore","capped":true}"#)?,
            rec(r#"{"t":100.7,"seq":31,"fn":"AntiHack.TestInsideTerrain","v":{"pos":["0x3f800000","0x40000000","0x0"],"ret":true}}"#)?,
            rec(r#"{"t":100.7,"seq":32,"fn":"AntiHack.AddViolation","user":44,"v":{"ply":66,"type":10,"amount":"0x42c80000"}}"#)?,
        ];
        let out = checks(&[], Some(&recs), 100.0);
        assert_eq!(out["42"], vec![0.5]);
        assert_eq!(out["44"].len(), 1, "a hit is its violation's player's");
        assert!(checks(&[], None, 0.0).is_empty(), "no source: ours keeps its own phase");
        Ok(())
    }

    #[test]
    fn a_players_first_check_counts_though_it_was_ignored() -> Result<(), String> {
        let ignored = |t: f64, seq: u64, depth: u32, user: u64| {
            rec(&format!(r#"{{"t":{t},"seq":{seq},"fn":"AntiHack.ShouldIgnore","depth":{depth},"user":{user},"v":{{"ply":{},"ret":true}}}}"#, user + 20))
        };
        let tested = [
            rec(r#"{"t":100.25,"seq":10,"fn":"AntiHack.ShouldIgnore","user":42,"v":{"ply":62,"ret":false}}"#)?,
            rec(r#"{"t":100.25,"seq":12,"fn":"AntiHack.TestInsideTerrain","v":{"pos":["0x0","0x0","0x0"],"ret":false}}"#)?,
        ];
        let first = [
            ignored(100.5, 20, 0, 43)?,
            ignored(100.75, 30, 4, 43)?,
            ignored(100.75, 31, 0, 43)?,
            ignored(100.5, 40, 4, 44)?,
            ignored(100.75, 41, 0, 44)?,
            rec(r#"{"t":100.5,"seq":50,"fn":"BasePlayer.UpdatePositionFromTick","ent":65,"user":45}"#)?,
            ignored(100.75, 60, 0, 45)?,
            rec(r#"{"t":101.0,"seq":70,"fn":"AntiHack.OnPlayerAddedToCache","depth":4,"user":46,"v":{"player":66,"index":0}}"#)?,
            ignored(101.25, 71, 0, 46)?,
            ignored(101.5, 72, 4, 46)?,
            rec(r#"{"t":102.0,"seq":80,"fn":"AntiHack.OnPlayerAddedToCache","depth":4,"user":46,"v":{"player":66,"index":0}}"#)?,
            ignored(102.25, 81, 0, 46)?,
            ignored(102.5, 82, 0, 46)?,
        ];
        assert!(checks(&[], Some(&first), 100.0).is_empty(), "no tested check: ours keeps its own phase");
        let out = checks(&[], Some(&[&tested[..], &first[..]].concat()), 100.0);
        assert_eq!(out["43"], vec![0.5], "the later one at the top is ValidateMoves'");
        assert!(!out.contains_key("44"), "a tick's call came first");
        assert!(!out.contains_key("45"), "a tick whose call the cap hid came first");
        assert_eq!(out["42"], vec![0.25]);
        assert_eq!(out["46"], vec![1.25, 2.25], "a reconnect starts anew");
        Ok(())
    }
}
