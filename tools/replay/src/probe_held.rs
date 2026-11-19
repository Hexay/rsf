//! An unsaved container's held entities from vanilla's `probe.jsonl`. Its contents are not in the
//! save (`enableSaving` off) though an item's held entity can be (crate 30502's pager 30506,
//! rotport-canrotate-s36); the container's `BaseNetworkable.Kill` names them: the deeper `Kill`s in
//! its body (`Item.Remove` → the held entity's `Kill`).

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::probes::Rec;

const KILL: &str = "BaseNetworkable.Kill";

/// Killed entity uid → the uids killed inside its `Kill`, in call order; seconds with `Kill`
/// capped are left out.
pub fn cascades(recs: &[Rec]) -> HashMap<u64, Vec<u64>> {
    let capped: HashSet<i64> = recs.iter().filter(|r| r.capped && r.f == KILL).map(|r| r.t.floor() as i64).collect();
    let mut out = HashMap::new();
    for (i, r) in recs.iter().enumerate() {
        let Some(e) = r.ent.filter(|_| r.f == KILL && !capped.contains(&(r.t.floor() as i64))) else { continue };
        let body = recs[i + 1..].iter().take_while(|c| !c.capped && c.depth > r.depth);
        let kills: Vec<u64> = body.filter(|c| c.f == KILL).filter_map(|c| c.ent).collect();
        if !kills.is_empty() {
            out.insert(e, kills);
        }
    }
    out
}

/// Sets each unsaved pin's `held`: the saved entities (`saved` uids) its `Kill` took down.
pub fn pin(world: &mut [Value], recs: &[Rec], saved: &HashSet<u64>) {
    let cascades = cascades(recs);
    for w in world.iter_mut().filter(|w| w["unsaved"].as_bool() == Some(true)) {
        let Some(kills) = w["uid"].as_u64().and_then(|u| cascades.get(&u)) else { continue };
        let held: Vec<u64> = kills.iter().copied().filter(|k| saved.contains(k)).collect();
        if !held.is_empty() {
            w["held"] = serde_json::json!(held);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(line: &str) -> Result<Rec, String> {
        serde_json::from_str(line).map_err(|e| e.to_string())
    }

    #[test]
    fn an_unsaved_crate_takes_its_saved_held_kills() -> Result<(), String> {
        let recs = vec![
            rec(r#"{"t":10.1,"seq":1,"fn":"JunkPile.SinkAndDestroy","depth":0,"ent":29984}"#)?,
            rec(r#"{"t":10.1,"seq":2,"fn":"BaseNetworkable.Kill","depth":1,"ent":30502}"#)?,
            rec(r#"{"t":10.1,"seq":3,"fn":"BaseNetworkable.Kill","depth":3,"ent":30506}"#)?,
            rec(r#"{"t":10.1,"seq":4,"fn":"BaseNetworkable.Kill","depth":3,"ent":30507}"#)?,
            rec(r#"{"t":10.1,"seq":5,"fn":"BaseNetworkable.Kill","depth":1,"ent":30508}"#)?,
        ];
        let mut world = vec![
            serde_json::json!({"uid": 30502, "unsaved": true}),
            serde_json::json!({"uid": 30508, "unsaved": true}),
            serde_json::json!({"uid": 29984}),
        ];
        pin(&mut world, &recs, &HashSet::from([30506]));
        assert_eq!(world[0]["held"], serde_json::json!([30506]));
        assert!(world[1]["held"].is_null() && world[2]["held"].is_null());
        Ok(())
    }
}
