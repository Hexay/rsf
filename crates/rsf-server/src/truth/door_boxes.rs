//! `doorboxes.json` (truth `doorpush`): each push-box door's `vehiclePhysBoxes` — the BoxCollider
//! and the box's pose relative to the door root, sampled over the open and the close clips by the
//! playing state's normalizedTime (0.05..0.85, where the boxes can be on). Into
//! [`super::base_parts::DoorFields`]' `push_boxes`.

use std::sync::Arc;

use rsf_physics::{Quat, Vec3, quat, v3};
use serde_json::Value;

use super::prefabs::Prefabs;
use crate::Error;

pub const FILE: &str = "doorboxes.json";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxPose {
    pub n: f32,
    pub position: Vec3,
    pub rotation: Quat,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PushBox {
    pub center: Vec3,
    pub size: Vec3,
    /// `TriggerBase.interestLayers`: a collider's layer must be in it.
    pub interest_layers: i32,
    pub open: Vec<BoxPose>,
    pub close: Vec<BoxPose>,
}

impl PushBox {
    /// The pose the clip shows at `n`: the last sample at or before it (the animator's frame).
    pub fn pose(&self, opening: bool, n: f32) -> Option<BoxPose> {
        let s = if opening { &self.open } else { &self.close };
        s.iter().rev().find(|p| p.n <= n).or(s.first()).copied()
    }
}

/// Sets every listed door's push boxes; a door the dump left out has none (no trigger runs).
pub fn apply(prefabs: &mut Prefabs, json: &str) -> Result<(), Error> {
    let bad = |m: &str| format!("{FILE}: {m}");
    let rows: Vec<Value> = serde_json::from_str(json).map_err(|e| bad(&e.to_string()))?;
    for row in rows {
        let id = row.get("prefabID").and_then(Value::as_u64).ok_or_else(|| bad("row without prefabID"))? as u32;
        let defs = row.get("boxes").and_then(Value::as_array).ok_or_else(|| bad(&format!("{id}: no boxes")))?;
        let side = |k: &str, i: usize| -> Result<Vec<BoxPose>, String> {
            let Some(list) = row.get(k).and_then(|s| s.get(i)).and_then(Value::as_array) else { return Ok(Vec::new()) };
            list.iter().map(|s| sample(s).ok_or_else(|| bad(&format!("{id} {k}[{i}]: bad sample")))).collect()
        };
        let mut boxes = Vec::new();
        for (i, d) in defs.iter().enumerate() {
            let (Some(center), Some(size)) = (vec(d.get("center")), vec(d.get("size"))) else { continue };
            let interest_layers = d.get("interestLayers").and_then(Value::as_i64).ok_or_else(|| bad(&format!("{id} box {i}: no interestLayers")))? as i32;
            boxes.push(PushBox { center, size, interest_layers, open: side("open", i)?, close: side("close", i)? });
        }
        if let Some(f) = prefabs.get_mut(id).and_then(|p| p.fields.base.door.as_mut()) {
            f.push_boxes = Some(Arc::new(boxes));
        }
    }
    Ok(())
}

fn floats(v: Option<&Value>) -> Option<Vec<f32>> {
    v?.as_array()?.iter().map(|x| x.as_f64().map(|x| x as f32)).collect()
}

fn vec(v: Option<&Value>) -> Option<Vec3> {
    match floats(v)?.as_slice() {
        [x, y, z] => Some(v3(*x, *y, *z)),
        _ => None,
    }
}

fn sample(v: &Value) -> Option<BoxPose> {
    match floats(Some(v))?.as_slice() {
        [n, px, py, pz, qx, qy, qz, qw] => Some(BoxPose { n: *n, position: v3(*px, *py, *pz), rotation: quat(*qx, *qy, *qz, *qw) }),
        _ => None,
    }
}
