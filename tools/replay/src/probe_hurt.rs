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

/// An `OnEntityEnter` this long before an `IsInterested` of the same entity is the enter that
/// started an empty trigger's `OnTick` (`OnObjects`: `InvokeRepeating(OnTick, 0, …)`).
const ENTER_TICK: f64 = 0.01;

/// `(pins'-clock time, net id)` of each NPC enter into an empty hurt trigger: its `OnEntityEnter`
/// followed at once by an `IsInterested` true. NPCs the window spawned (a `ServerInit`) are left
/// out: their vanilla ids are not ours.
pub fn npc_enters(recs: &[Rec], origin: f64) -> Vec<(f64, u64)> {
    let players = player_users(recs);
    let spawned: std::collections::HashSet<u64> = recs.iter().filter(|r| r.f == "BaseEntity.ServerInit").filter_map(|r| r.ent).collect();
    let mut entered: std::collections::HashMap<u64, Vec<f64>> = std::collections::HashMap::new();
    for r in recs.iter().filter(|r| r.f == "TriggerBase.OnEntityEnter") {
        if let Some(e) = r.v.get("ent").and_then(Value::as_u64) {
            entered.entry(e).or_default().push(r.t);
        }
    }
    let mut out: Vec<(f64, u64)> = recs
        .iter()
        .filter(|r| r.f == "TriggerHurtNotChild.IsInterested" && r.t >= origin && r.v.get("ret") == Some(&Value::Bool(true)))
        .filter_map(|r| {
            let e = r.v.get("ent")?.as_u64()?;
            if players.contains_key(&e) || spawned.contains(&e) {
                return None;
            }
            let at = entered.get(&e)?.iter().copied().filter(|&t| t <= r.t && r.t - t <= ENTER_TICK).reduce(f64::max)?;
            Some((at - origin, e))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.dedup();
    out
}

/// Pins'-clock times of every non-player `OnEntityEnter` (any trigger, window-spawned included),
/// or None when the window recorded none (enters not probed).
pub fn npc_enter_times(recs: &[Rec], origin: f64) -> Option<Vec<f64>> {
    let all: Vec<&Rec> = recs.iter().filter(|r| r.f == "TriggerBase.OnEntityEnter").collect();
    if all.is_empty() {
        return None;
    }
    let players = player_users(recs);
    let mut out: Vec<f64> = all
        .into_iter()
        .filter(|r| r.t >= origin && r.v.get("ent").and_then(Value::as_u64).is_some_and(|e| !players.contains_key(&e)))
        .map(|r| r.t - origin)
        .collect();
    out.sort_by(f64::total_cmp);
    Some(out)
}

/// Only a window that probed `IsInterested` pins (an empty list then means no enters).
pub fn pin(pins: &mut Value, recs: &[Rec], origin: f64) {
    if !recs.iter().any(|r| r.f == "TriggerHurtNotChild.IsInterested") {
        return;
    }
    pins["hurt_enters"] = enters(recs, origin).into_iter().map(|(t, userid)| json!({ "t": t, "userid": userid })).collect();
    pins["hurt_npc_enters"] = npc_enters(recs, origin).into_iter().map(|(t, ent)| json!({ "t": t, "ent": ent })).collect();
    pins["hurt_capped"] = recs
        .iter()
        .filter(|r| r.capped && r.f == "TriggerHurtNotChild.IsInterested" && r.cap_end >= origin)
        .map(|r| json!([r.t - origin, r.cap_end - origin]))
        .collect();
    if let Some(times) = npc_enter_times(recs, origin) {
        pins["hurt_npc_enter_times"] = json!(times);
    }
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

    #[test]
    fn npc_enters_need_the_ticks_own_enter() -> Result<(), String> {
        let recs = [
            rec(r#"{"t":101.000,"seq":1,"fn":"TriggerBase.OnEntityEnter","v":{"ent":29124}}"#)?,
            rec(r#"{"t":101.003,"seq":2,"fn":"TriggerHurtNotChild.IsInterested","v":{"ent":29124,"ret":true}}"#)?,
            rec(r#"{"t":102.003,"seq":3,"fn":"TriggerHurtNotChild.IsInterested","v":{"ent":29124,"ret":true}}"#)?,
            rec(r#"{"t":103.000,"seq":4,"fn":"BaseEntity.ServerInit","ent":36723}"#)?,
            rec(r#"{"t":103.100,"seq":5,"fn":"TriggerBase.OnEntityEnter","v":{"ent":36723}}"#)?,
            rec(r#"{"t":103.102,"seq":6,"fn":"TriggerHurtNotChild.IsInterested","v":{"ent":36723,"ret":true}}"#)?,
        ];
        let e = npc_enters(&recs, 100.0);
        assert_eq!(e.len(), 1, "a later tick and a window-spawned NPC are no enters: {e:?}");
        assert!((e[0].0 - 1.0).abs() < 1e-9 && e[0].1 == 29124);
        let times = npc_enter_times(&recs, 100.0).ok_or("enters were probed")?;
        assert_eq!(times.len(), 2, "window-spawned NPCs count: {times:?}");
        assert!(npc_enter_times(&recs[1..2], 100.0).is_none(), "no enter records: not probed");
        Ok(())
    }

    #[test]
    fn capped_seconds_are_pinned() -> Result<(), String> {
        let mut recs = vec![
            rec(r#"{"t":101.2,"seq":1,"fn":"TriggerHurtNotChild.IsInterested","v":{"ent":1,"ret":true}}"#)?,
            rec(r#"{"t":102.4,"seq":2,"fn":"TriggerHurtNotChild.IsInterested","capped":true}"#)?,
        ];
        recs.iter_mut().for_each(|r| r.cap_end = r.t.floor() + 1.0);
        let mut pins = json!({});
        pin(&mut pins, &recs, 100.0);
        let span = pins["hurt_capped"][0].as_array().ok_or("one capped span")?;
        assert!((span[0].as_f64().unwrap_or(0.0) - 2.4).abs() < 1e-9 && (span[1].as_f64().unwrap_or(0.0) - 3.0).abs() < 1e-9);
        Ok(())
    }
}
