//! Vanilla's metabolism ticks per user, from its `probe.jsonl` (`PlayerMetabolism.RunMetabolism`):
//! when each ran and its `delta`. The tick counts admitted per-player updates, so a server hitch
//! (an update lost) or a different EnterGame frame shifts it by 125 ms steps; the pin keeps ours
//! on vanilla's (`metabolism::update`).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::probes::{Rec, player_users};

/// `{userid: [[t, delta], …]}`, `t` on the pins' clock (`origin`: its unix start), ascending.
/// Ticks of sleepers no record ties to a user are dropped.
pub fn ticks(recs: &[Rec], origin: f64) -> BTreeMap<String, Vec<[f64; 2]>> {
    let users = player_users(recs);
    let mut out: BTreeMap<String, Vec<[f64; 2]>> = BTreeMap::new();
    for r in recs.iter().filter(|r| r.f == "PlayerMetabolism.RunMetabolism" && r.t >= origin) {
        let Some(user) = r.v.get("ownerEntity").and_then(Value::as_u64).and_then(|e| users.get(&e)) else {
            continue;
        };
        let Some(delta) = r.v.get("delta").and_then(f32_bits) else { continue };
        out.entry(user.to_string()).or_default().push([r.t - origin, f64::from(delta)]);
    }
    for v in out.values_mut() {
        v.sort_by(|a, b| a[0].total_cmp(&b[0]));
    }
    out
}

/// `{userid: [[t, from, to, deltaTime], …]}` of vanilla's moving `BasePlayer.UpdateEstimatedVelocity`
/// calls (f32 bits; `t` on the pins' clock), ascending: the tick's `TickDeltaTime`, summed over
/// frames a capture without ClockTap `frames` does not record (rsf_server::metabolism::pins).
pub fn velocity_dts(recs: &[Rec], origin: f64) -> BTreeMap<String, Vec<VelocityCall>> {
    let mut out: BTreeMap<String, Vec<VelocityCall>> = BTreeMap::new();
    for r in recs.iter().filter(|r| r.f == "BasePlayer.UpdateEstimatedVelocity" && r.t >= origin) {
        let (Some(user), Some(from), Some(to), Some(dt)) = (r.user, vec3_bits(r.v.get("lastPos")), vec3_bits(r.v.get("currentPos")), r.v.get("deltaTime").and_then(bits)) else {
            continue;
        };
        if from != to {
            out.entry(user.to_string()).or_default().push((r.t - origin, from, to, dt));
        }
    }
    for v in out.values_mut() {
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    out
}

/// `(t, from, to, deltaTime)`.
type VelocityCall = (f64, [u32; 3], [u32; 3], u32);

fn vec3_bits(v: Option<&Value>) -> Option<[u32; 3]> {
    let a = v?.as_array()?;
    Some([bits(a.first()?)?, bits(a.get(1)?)?, bits(a.get(2)?)?])
}

fn bits(v: &Value) -> Option<u32> {
    u32::from_str_radix(v.as_str()?.strip_prefix("0x")?, 16).ok()
}

fn f32_bits(v: &Value) -> Option<f32> {
    bits(v).map(f32::from_bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(line: &str) -> Result<Rec, String> {
        serde_json::from_str(line).map_err(|e| e.to_string())
    }

    #[test]
    fn ticks_per_user_on_the_pins_clock() -> Result<(), String> {
        let recs = [
            rec(r#"{"t":100.5,"seq":1,"fn":"BasePlayer.Respawn","ent":7,"user":42}"#)?,
            rec(r#"{"t":99.0,"seq":2,"fn":"PlayerMetabolism.RunMetabolism","v":{"ownerEntity":7,"delta":"0x3f880000"}}"#)?,
            rec(r#"{"t":103.0,"seq":3,"fn":"PlayerMetabolism.RunMetabolism","v":{"ownerEntity":7,"delta":"0x3f880000"}}"#)?,
            rec(r#"{"t":104.0,"seq":4,"fn":"PlayerMetabolism.RunMetabolism","v":{"ownerEntity":8,"delta":"0x40000000"}}"#)?,
        ];
        let out = ticks(&recs, 100.0);
        assert_eq!(out.len(), 1, "an unknown owner is dropped");
        assert_eq!(out["42"], vec![[3.0, 1.0625]], "before the origin is dropped");
        Ok(())
    }

    #[test]
    fn velocity_dts_keep_moving_calls() -> Result<(), String> {
        let ev = |t: f64, to: &str| rec(&format!(r#"{{"t":{t},"seq":1,"fn":"BasePlayer.UpdateEstimatedVelocity","ent":7,"user":42,"v":{{"lastPos":["0x1","0x2","0x3"],"currentPos":["0x1","0x2","{to}"],"deltaTime":"0x3d000000"}}}}"#));
        let out = velocity_dts(&[ev(101.0, "0x4")?, ev(102.0, "0x3")?, ev(99.0, "0x5")?], 100.0);
        assert_eq!(out["42"], vec![(1.0, [1, 2, 3], [1, 2, 4], 0x3d00_0000)]);
        Ok(())
    }
}
