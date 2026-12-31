//! `vines.json` (tools/truth): each `VineSwingingTree` prefab's `LaunchPoints` in array order, poses relative to the
//! prefab root (hex bits), ranges, arc settings and arrival points. Optional: without it no tree has a launch point.

use std::collections::HashMap;

use rsf_physics::{Quat, Vec3};
use serde_json::Value;

use super::world_bounds::{bits, rot, vec};
use crate::Error;

pub const FILE: &str = "vines.json";

/// A `VineLaunchPoint`'s serialized fields.
#[derive(Debug, Clone, PartialEq)]
pub struct LaunchPointDef {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
    /// `VineArrivalPoints`' positions.
    pub arrivals: Vec<Vec3>,
    pub maximum_destination_range: f32,
    pub minimum_destination_range: f32,
    pub max_distance_height: f32,
    pub min_distance_height: f32,
    pub angle: f32,
    pub vine_spawn_offset: f32,
    pub use_level_direction: bool,
    /// `VineMountablePrefab`
    pub vine: String,
}

#[derive(Debug, Clone, Default)]
pub struct LaunchPoints(HashMap<u32, Vec<LaunchPointDef>>);

impl LaunchPoints {
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("vines: {e}"))?;
        let mut by_id = HashMap::new();
        for p in v["prefabs"].as_array().ok_or("vines: no prefabs")? {
            let id = p["prefabID"].as_u64().and_then(|i| u32::try_from(i).ok()).ok_or("vines: prefabID")?;
            let points = p["launchPoints"].as_array().into_iter().flatten().map(point).collect::<Result<_, _>>();
            by_id.insert(id, points.map_err(|m| format!("vines: {id}: {m}"))?);
        }
        Ok(Self(by_id))
    }

    pub fn of(&self, prefab: u32) -> &[LaunchPointDef] {
        self.0.get(&prefab).map_or(&[], Vec::as_slice)
    }
}

fn point(v: &Value) -> Result<LaunchPointDef, &'static str> {
    let pose = &v["pose"];
    let arrivals = v["arrivalPoints"].as_array().into_iter().flatten().map(|a| vec(&a["localPosition"]).ok_or("arrivalPoints"));
    Ok(LaunchPointDef {
        position: vec(&pose["localPosition"]).ok_or("localPosition")?,
        rotation: rot(&pose["localRotation"]).ok_or("localRotation")?,
        scale: vec(&pose["lossyScale"]).ok_or("lossyScale")?,
        arrivals: arrivals.collect::<Result<_, _>>()?,
        maximum_destination_range: bits(&v["maximumDestinationRange"]).ok_or("maximumDestinationRange")?,
        minimum_destination_range: bits(&v["minimumDestinationRange"]).ok_or("minimumDestinationRange")?,
        max_distance_height: bits(&v["maxDistanceHeight"]).ok_or("maxDistanceHeight")?,
        min_distance_height: bits(&v["minDistanceHeight"]).ok_or("minDistanceHeight")?,
        angle: bits(&v["angle"]).ok_or("angle")?,
        vine_spawn_offset: bits(&v["vineSpawnOffset"]).ok_or("vineSpawnOffset")?,
        use_level_direction: v["useLevelDirection"].as_bool().ok_or("useLevelDirection")?,
        vine: v["vineMountablePrefab"].as_str().ok_or("vineMountablePrefab")?.to_owned(),
    })
}
