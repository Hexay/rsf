//! A junkpile's sink group from vanilla's `probe.jsonl`: the `BaseNetworkable.Kill`s directly inside
//! its `JunkPile.SinkAndDestroy`. The wire's guess (world.rs, destroys within 1 ms of
//! `CLIENT_StartSink`) misses a slow kill (social2-poi-s38: crate 30299's came 2.4 ms early) and
//! takes another call's (a `KillMe` in the same frame).

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use rsf_server::populate::junkpile::SINK_DEPTH;

use crate::probes::Rec;

const SINK: &str = "JunkPile.SinkAndDestroy";
const KILL: &str = "BaseNetworkable.Kill";

/// Pile uid → the uids its sink killed; piles in a second with `Kill` capped are left out.
pub fn groups(recs: &[Rec]) -> HashMap<u64, Vec<u64>> {
    let capped: HashSet<i64> = recs.iter().filter(|r| r.capped && r.f == KILL).map(|r| r.t.floor() as i64).collect();
    let mut out = HashMap::new();
    for (i, r) in recs.iter().enumerate() {
        let Some(pile) = r.ent.filter(|_| r.f == SINK && !capped.contains(&(r.t.floor() as i64))) else { continue };
        // In `seq` (entry) order the call's own records follow it, deeper than it.
        let body = recs[i + 1..].iter().take_while(|c| !c.capped && c.depth > r.depth);
        let mut kills: Vec<u64> = body.filter(|c| c.f == KILL && c.depth == r.depth + 1).filter_map(|c| c.ent).collect();
        kills.sort_unstable();
        out.insert(pile, kills);
    }
    out
}

/// Pins the sinks no client was near enough to be told of (`CLIENT_StartSink` goes to the pile's group), then replaces
/// each pinned pile's wire `sink_group` with its probed one. A pile first seen `sunk` stands undropped until its sink
/// (social2-poi-s38: 25820, dropped twice, was no longer vanilla's). `origin`: the pins' clock.
pub fn pin(world: &mut [Value], recs: &[Rec], origin: f64) {
    let groups = groups(recs);
    let sinks: HashMap<u64, f64> =
        recs.iter().filter(|r| r.f == SINK && !r.capped && r.t >= origin).filter_map(|r| Some((r.ent?, r.t - origin))).collect();
    for w in world.iter_mut() {
        let Some(uid) = w["uid"].as_u64() else { continue };
        if let Some(t) = sinks.get(&uid).filter(|_| w["sink"].is_null()) {
            w["sink"] = serde_json::json!(t);
            if w["sunk"] == true && let Some(y) = w["pos"][1].as_f64() {
                w["pos"][1] = serde_json::json!(y as f32 + SINK_DEPTH);
            }
        }
        if let Some(g) = groups.get(&uid).filter(|_| !w["sink"].is_null()) {
            w["sink_group"] = serde_json::json!(g);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rec(line: &str) -> Result<Rec, String> {
        serde_json::from_str(line).map_err(|e| e.to_string())
    }

    #[test]
    fn a_sink_no_client_was_told_of_is_pinned_from_its_probe() -> Result<(), String> {
        let recs = [
            rec(r#"{"t":9.0,"seq":1,"fn":"JunkPile.SinkAndDestroy","depth":0,"ent":1}"#)?,
            rec(r#"{"t":12.5,"seq":2,"fn":"JunkPile.SinkAndDestroy","depth":0,"ent":2}"#)?,
            rec(r#"{"t":12.5,"seq":3,"fn":"BaseNetworkable.Kill","depth":1,"ent":20}"#)?,
            rec(r#"{"t":13.0,"seq":4,"fn":"JunkPile.SinkAndDestroy","depth":0,"ent":3}"#)?,
        ];
        let mut world = [json!({"uid": 1}), json!({"uid": 2}), json!({"uid": 3, "sink": 2.75}), json!({"uid": 4})];
        pin(&mut world, &recs, 10.0);
        assert_eq!(world[0]["sink"], Value::Null, "sank before the pins' clock starts");
        assert_eq!((&world[1]["sink"], &world[1]["sink_group"]), (&json!(2.5), &json!([20])));
        assert_eq!(world[2]["sink"], json!(2.75), "the wire's time stands");
        assert_eq!(world[3], json!({"uid": 4}));
        Ok(())
    }

    #[test]
    fn a_pile_first_seen_sunk_stands_undropped_until_its_sink() -> Result<(), String> {
        let recs = [rec(r#"{"t":12.5,"seq":1,"fn":"JunkPile.SinkAndDestroy","depth":0,"ent":1}"#)?];
        let sunk = |uid: u64| json!({"uid": uid, "pos": [1.0, -1.5, 2.0], "sunk": true});
        let mut world = [sunk(1), sunk(2)];
        pin(&mut world, &recs, 10.0);
        assert_eq!(world[0]["pos"], json!([1.0, 3.5, 2.0]));
        assert_eq!(world[1]["pos"], json!([1.0, -1.5, 2.0]), "its sink is not in the recording");
        Ok(())
    }

    #[test]
    fn a_sink_takes_only_its_own_kills() -> Result<(), String> {
        let recs = [
            rec(r#"{"t":10.1,"seq":1,"fn":"JunkPile.KillMe","depth":0,"ent":25840}"#)?,
            rec(r#"{"t":10.1,"seq":2,"fn":"BaseNetworkable.Kill","depth":1,"ent":25840}"#)?,
            rec(r#"{"t":10.1,"seq":3,"fn":"JunkPile.SinkAndDestroy","depth":0,"ent":29643}"#)?,
            rec(r#"{"t":10.1,"seq":4,"fn":"BaseNetworkable.Kill","depth":1,"ent":30}"#)?,
            rec(r#"{"t":10.1,"seq":5,"fn":"BaseNetworkable.Kill","depth":2,"ent":31}"#)?,
            rec(r#"{"t":10.1,"seq":6,"fn":"BaseNetworkable.Kill","depth":1,"ent":20}"#)?,
            rec(r#"{"t":10.1,"seq":7,"fn":"BaseNetworkable.Kill","depth":0,"ent":99}"#)?,
            rec(r#"{"t":12.0,"seq":8,"fn":"BaseNetworkable.Kill","capped":true}"#)?,
            rec(r#"{"t":12.5,"seq":9,"fn":"JunkPile.SinkAndDestroy","depth":0,"ent":29630}"#)?,
        ];
        let g = groups(&recs);
        assert_eq!(g.get(&29643), Some(&vec![20, 30]), "the KillMe's and a nested kill are not the sink's");
        assert!(!g.contains_key(&29630), "capped second: the wire's group stands");
        Ok(())
    }
}
