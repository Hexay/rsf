//! Vanilla's 16 Hz `FixedUpdate` grid from physics-step records in `probe.jsonl`: trigger
//! enter/leave callbacks (unprobed caller: the step's PhysX trigger pairs) and
//! `TriggerPlayerForce.ProcessContentsFixed`. Extends `rsf.pins` `fixed_grid` (bodies.rs) for
//! windows whose bodies don't phase it (phase-terrainslice-s1: a car's repel trigger ticks).

use serde_json::{Value, json};

use crate::bodies::FIXED_DT;
use crate::probes::Rec;

const STEP_FNS: [&str; 3] = ["TriggerBase.OnEntityEnter", "TriggerBase.OnEntityLeave", "TriggerPlayerForce.ProcessContentsFixed"];

/// Records closer than this belong to one step's frame (s).
const SAME_STEP: f64 = 0.01;

/// `[pins'-clock time, grid phase]` per recorded step: the step's first record stands for its
/// start (a step's records come after it, in its frame).
pub fn steps(recs: &[Rec], origin: f64) -> Vec<[f64; 2]> {
    let mut ts: Vec<f64> = recs.iter().filter(|r| r.depth == 0 && r.t >= origin && STEP_FNS.contains(&r.f.as_str())).map(|r| r.t - origin).collect();
    ts.sort_by(f64::total_cmp);
    let mut out: Vec<[f64; 2]> = Vec::new();
    let mut last = f64::NEG_INFINITY;
    for t in ts {
        if t - last > SAME_STEP {
            out.push([t, t.rem_euclid(FIXED_DT)]);
        }
        last = t;
    }
    out
}

/// Adds the recorded steps to `pins["fixed_grid"]`, in time order.
pub fn pin(pins: &mut Value, recs: &[Rec], origin: f64) {
    let steps = steps(recs, origin);
    if steps.is_empty() {
        return;
    }
    let mut grid: Vec<[f64; 2]> = serde_json::from_value(pins["fixed_grid"].take()).unwrap_or_default();
    grid.extend(steps);
    grid.sort_by(|a, b| a[0].total_cmp(&b[0]));
    pins["fixed_grid"] = json!(grid);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(line: &str) -> Result<Rec, String> {
        serde_json::from_str(line).map_err(|e| e.to_string())
    }

    #[test]
    fn one_entry_per_step_from_its_first_record() -> Result<(), String> {
        let recs = [
            rec(r#"{"t":100.5,"seq":1,"fn":"TriggerBase.OnEntityEnter","v":{"ent":1}}"#)?,
            rec(r#"{"t":100.502,"seq":2,"fn":"TriggerBase.OnEntityEnter","v":{"ent":2}}"#)?,
            rec(r#"{"t":100.6,"seq":3,"fn":"TriggerBase.OnEntityEnter","depth":2,"v":{"ent":3}}"#)?,
            rec(r#"{"t":100.5625,"seq":4,"fn":"TriggerPlayerForce.ProcessContentsFixed","v":{}}"#)?,
            rec(r#"{"t":99.0,"seq":5,"fn":"TriggerBase.OnEntityLeave","v":{"ent":1}}"#)?,
        ];
        let s = steps(&recs, 100.0);
        assert_eq!(s.len(), 2, "same-step, called and pre-window records dropped: {s:?}");
        assert!((s[0][0] - 0.5).abs() < 1e-9 && (s[0][1] - 0.0).abs() < 1e-9);
        assert!((s[1][0] - 0.5625).abs() < 1e-9 && s[1][1].abs() < 1e-9);
        let mut pins = json!({ "fixed_grid": [[0.55, 0.01]] });
        pin(&mut pins, &recs, 100.0);
        assert_eq!(pins["fixed_grid"].as_array().map(Vec::len), Some(3));
        Ok(())
    }
}
