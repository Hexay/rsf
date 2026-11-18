//! Vanilla's hurt-trigger enters from `probe.jsonl`: each `TriggerHurtNotChild.IsInterested` that
//! took a real player (`rsf.pins` `hurt_enters`; ours: rsf-server vehicle/hurt_pins.rs).

use serde_json::{Value, json};

use crate::probes::{Rec, player_users};

/// `(pins'-clock time, userid)` of each recorded enter, in time order.
pub fn enters(recs: &[Rec], origin: f64) -> Vec<(f64, u64)> {
    let players = player_users(recs);
    let mut out: Vec<(f64, u64)> = recs
        .iter()
        .filter(|r| r.f == "TriggerHurtNotChild.IsInterested" && r.t >= origin && r.v.get("ret") == Some(&Value::Bool(true)))
        .filter_map(|r| players.get(&r.v.get("ent")?.as_u64()?).filter(|&&u| u > u64::from(u32::MAX)).map(|&u| (r.t - origin, u)))
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// Only a window that probed `IsInterested` pins (an empty list then means no enters).
pub fn pin(pins: &mut Value, recs: &[Rec], origin: f64) {
    if !recs.iter().any(|r| r.f == "TriggerHurtNotChild.IsInterested") {
        return;
    }
    pins["hurt_enters"] = enters(recs, origin).into_iter().map(|(t, userid)| json!({ "t": t, "userid": userid })).collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(line: &str) -> Result<Rec, String> {
        serde_json::from_str(line).map_err(|e| e.to_string())
    }

    #[test]
    fn enters_are_taken_players_by_userid() -> Result<(), String> {
        let recs = [
            rec(r#"{"t":100.5,"seq":1,"fn":"BasePlayer.Die","ent":37341,"user":76561190000000002}"#)?,
            rec(r#"{"t":101.2,"seq":2,"fn":"TriggerHurtNotChild.IsInterested","v":{"ent":37341,"ret":true}}"#)?,
            rec(r#"{"t":101.3,"seq":3,"fn":"TriggerHurtNotChild.IsInterested","v":{"ent":37341,"ret":false}}"#)?,
            rec(r#"{"t":101.4,"seq":4,"fn":"TriggerHurtNotChild.IsInterested","v":{"ent":99,"ret":true}}"#)?,
            rec(r#"{"t":99.0,"seq":5,"fn":"TriggerHurtNotChild.IsInterested","v":{"ent":37341,"ret":true}}"#)?,
        ];
        let e = enters(&recs, 100.0);
        assert_eq!(e.len(), 1, "refused, non-player and pre-window enters dropped: {e:?}");
        assert!((e[0].0 - 1.2).abs() < 1e-9 && e[0].1 == 76561190000000002);
        Ok(())
    }
}
