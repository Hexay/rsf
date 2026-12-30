//! `TriggerTrainCollisions` of components.json: the boxes at a train car's two ends, in prefab space.

use rsf_physics::{Quat, Vec3, v3};
use serde_json::Value;

use super::vehicle_parts::{quat, vec3};

#[derive(Debug, Clone, PartialEq)]
pub struct TrainEnd {
    /// `location == Front`
    pub front: bool,
    pub interest_layers: i32,
    pub center: Vec3,
    pub size: Vec3,
    pub rotation: Quat,
}

pub fn parse(c: &Value) -> Option<TrainEnd> {
    let col = c.get("$colliders").and_then(Value::as_array)?.first()?;
    let scale = vec3(col.get("lossyScale")).unwrap_or(v3(1.0, 1.0, 1.0));
    Some(TrainEnd {
        front: c.get("location").and_then(Value::as_str)? == "Front",
        interest_layers: c.get("$interestLayers").and_then(Value::as_i64).and_then(|v| i32::try_from(v).ok())?,
        center: vec3(col.get("center"))?,
        size: vec3(col.get("size"))?.mul_elem(scale),
        rotation: quat(col.get("rotation")),
    })
}
