//! `MLRS` fields from entities.json (rotator speeds and limits, range, tubes, prefabs); the
//! rotator chain's local poses are components.json's `MLRSNodes` (`truth::components`).

use rsf_physics::{Vec3, v3};
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MlrsFields {
    pub h_rot_speed: f32,
    pub v_rot_speed: f32,
    pub v_rot_max: f32,
    pub min_range: f32,
    pub target_area_radius: f32,
    /// `rocketTubes[].firingOffset`.
    pub tubes: Vec<Vec3>,
    /// `mlrsRocket`, `rocketStoragePrefab`, `dashboardStoragePrefab` (paths).
    pub rocket: String,
    pub rocket_storage: String,
    pub dashboard_storage: String,
}

pub fn parse(v: &Value, chain: &[String]) -> Option<MlrsFields> {
    if !chain.iter().any(|c| c == "MLRS") {
        return None;
    }
    let f = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d) as f32;
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    let c = |o: &Value, k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let tubes = v.get("rocketTubes").and_then(Value::as_array).into_iter().flatten();
    let tubes = tubes.filter_map(|t| t.get("firingOffset")).map(|o| v3(c(o, "x"), c(o, "y"), c(o, "z"))).collect();
    Some(MlrsFields {
        h_rot_speed: f("hRotSpeed", 25.0),
        v_rot_speed: f("vRotSpeed", 10.0),
        v_rot_max: f("vRotMax", 85.0),
        min_range: f("minRange", 200.0),
        target_area_radius: f("targetAreaRadius", 30.0),
        tubes,
        rocket: s("mlrsRocket"),
        rocket_storage: s("rocketStoragePrefab"),
        dashboard_storage: s("dashboardStoragePrefab"),
    })
}
