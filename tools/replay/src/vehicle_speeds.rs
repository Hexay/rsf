//! Vanilla's `GroundVehicle.GetSpeed` at each fixed step it changes (data/probes.toml: the call
//! inside each `VehicleFixedUpdate`, `changes = true`), onto each `vehicle_tracks` entry as `speeds`:
//! `[pins'-clock time, speed]`, each held until the next (ours: rsf-server vehicle/hurt.rs `speed`).

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::probes::Rec;

/// Each probed vehicle's `(time, GetSpeed)`, in time order; the last value before `origin` opens
/// the series at 0 (the window's slice starts before its start mark).
pub fn speeds(recs: &[Rec], origin: f64) -> HashMap<u64, Vec<(f64, f32)>> {
    let mut all: HashMap<u64, Vec<(f64, f32)>> = HashMap::new();
    for r in recs.iter().filter(|r| r.f.ends_with(".GetSpeed")) {
        let (Some(ent), Some(v)) = (r.ent, r.v.get("ret").and_then(crate::probes::f32_of)) else { continue };
        all.entry(ent).or_default().push((r.t - origin, v));
    }
    for s in all.values_mut() {
        s.sort_by(|a, b| a.0.total_cmp(&b.0));
        let before = s.iter().take_while(|p| p.0 < 0.0).count();
        if before > 0 {
            s.drain(..before - 1);
            s[0].0 = 0.0;
        }
    }
    all
}

/// Only a window that probed `GetSpeed` pins; its tracks without a record keep no `speeds`.
pub fn pin(pins: &mut Value, recs: &[Rec], origin: f64) {
    let by_ent = speeds(recs, origin);
    if by_ent.is_empty() {
        return;
    }
    let Some(tracks) = pins["vehicle_tracks"].as_array_mut() else { return };
    for t in tracks {
        if let Some(s) = t["uid"].as_u64().and_then(|u| by_ent.get(&u)) {
            t["speeds"] = json!(s);
        }
    }
}
