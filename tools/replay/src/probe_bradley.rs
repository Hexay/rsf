//! Vanilla's Bradley hull poses for `rsf.pins` `bradley`: the window's `BradleyAPC.FixedUpdate` /
//! `LateUpdate` records (data/vector-probes/bradley.toml) in call order, as recorded, each with
//! its pins'-clock time `pt` (a replay's frames are not vanilla's: LateUpdate goes by time). Ours plays
//! them through `rsf_server::events::bradley::pins` (docs/server/BRADLEY.md § Pins): without them
//! a replayed Bradley never moves (its drive is PhysX).

use serde_json::{Value, json};

use crate::probes::Rec;

const FNS: [&str; 2] = ["BradleyAPC.FixedUpdate", "BradleyAPC.LateUpdate"];

pub fn records(recs: &[Rec], origin: f64) -> Vec<Value> {
    recs.iter()
        .filter(|r| r.t >= origin && FNS.contains(&r.f.as_str()))
        .map(|r| json!({"fn": r.f, "ent": r.ent, "v": r.v, "pt": r.t - origin}))
        .collect()
}

pub fn pin(pins: &mut Value, recs: &[Rec], origin: f64) {
    let b = records(recs, origin);
    if !b.is_empty() {
        pins["bradley"] = Value::Array(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_windows_pose_records_in_order() -> Result<(), String> {
        let rec = |l: &str| serde_json::from_str::<Rec>(l).map_err(|e| e.to_string());
        let recs = [
            rec(r#"{"t":99.0,"seq":1,"fn":"BradleyAPC.FixedUpdate","ent":7,"v":{}}"#)?,
            rec(r#"{"t":100.5,"seq":2,"fn":"BradleyAPC.FixedUpdate","ent":7,"v":{"a":1}}"#)?,
            rec(r#"{"t":100.6,"seq":3,"fn":"BradleyAPC.FireGun","ent":7,"v":{}}"#)?,
            rec(r#"{"t":100.7,"seq":4,"fn":"BradleyAPC.LateUpdate","ent":7,"v":{}}"#)?,
        ];
        let mut pins = json!({});
        pin(&mut pins, &recs, 100.0);
        let fns: Vec<&str> = pins["bradley"].as_array().ok_or("no bradley")?.iter().filter_map(|r| r["fn"].as_str()).collect();
        assert_eq!(fns, ["BradleyAPC.FixedUpdate", "BradleyAPC.LateUpdate"]);
        assert_eq!(pins["bradley"][0]["v"]["a"], 1);
        assert!(pins["bradley"][1]["pt"].as_f64().is_some_and(|pt| (pt - 0.7).abs() < 1e-9));
        Ok(())
    }
}
