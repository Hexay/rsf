//! `MagnetCrane` tuning fields from entities.json (`customInertiaTensor` isn't dumped: the
//! physics hook that reads it is a no-op, `vehicle::engine::crane`).

use serde_json::Value;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CraneFields {
    pub arm1_speed: f32,
    pub arm2_speed: f32,
    pub turn_yaw_speed: f32,
    pub max_distance_from_origin: f32,
}

pub fn parse(v: &Value, chain: &[String]) -> Option<CraneFields> {
    if !chain.iter().any(|c| c == "MagnetCrane") {
        return None;
    }
    let f = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d) as f32;
    Some(CraneFields {
        arm1_speed: f("arm1Speed", 0.01),
        arm2_speed: f("arm2Speed", 0.01),
        turn_yaw_speed: f("turnYawSpeed", 0.01),
        max_distance_from_origin: f("maxDistanceFromOrigin", 0.0),
    })
}
