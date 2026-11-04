//! Vanilla's metabolism ticks per user, from its `probe.jsonl` (`PlayerMetabolism.RunMetabolism`):
//! when each ran and its `delta`. The tick counts admitted per-player updates, so a server hitch
//! (an update lost) or a different EnterGame frame shifts it by 125 ms steps; the pin keeps ours
//! on vanilla's (`metabolism::update`).

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;

use crate::probes::Rec;

/// `{userid: [[t, delta], …]}`, `t` on the pins' clock (`origin`: its unix start), ascending.
/// Ticks of sleepers no record ties to a user are dropped.
pub fn ticks(recs: &[Rec], origin: f64) -> BTreeMap<String, Vec<[f64; 2]>> {
    let mut users: HashMap<u64, u64> = HashMap::new();
    let mut out: BTreeMap<String, Vec<[f64; 2]>> = BTreeMap::new();
    for r in recs {
        if let (Some(ent), Some(user)) = (r.ent, r.user)
            && r.f.starts_with("BasePlayer.")
        {
            users.insert(ent, user);
        }
    }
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

fn f32_bits(v: &Value) -> Option<f32> {
    let hex = v.as_str()?.strip_prefix("0x")?;
    u32::from_str_radix(hex, 16).ok().map(f32::from_bits)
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
}
