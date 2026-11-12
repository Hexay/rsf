//! spawnchecks.json (truth `spawnchecks` dumper): per prefab, the PrefabAttributes
//! `SpawnHandler.Validate` applies, in `PrefabAttribute.server.FindAll` order. Positions are the
//! attributes' `worldPosition` (prefab-root space).

use std::collections::HashMap;

use serde_json::Value;

use crate::math::Vec3;
use crate::spawn::quat::Quat;
use crate::spawn::SpawnFilter;

#[derive(Debug, Clone)]
pub struct TerrainFilter {
    pub pos: Vec3,
    pub filter: SpawnFilter,
    pub check_placement_map: bool,
    pub check_terrain_bounds: bool,
    pub check_topology_radius: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct TerrainAnchor {
    pub pos: Vec3,
    pub extents: f32,
    pub offset: f32,
    pub radius: f32,
    pub slope_scale: f32,
}

/// `TerrainCheck` (`extents`) and `WaterCheck` (no extents) share the shape.
#[derive(Debug, Clone, Copy)]
pub struct PointCheck {
    pub pos: Vec3,
    pub rotate: bool,
    pub extents: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct VolumeCheck {
    pub pos: Vec3,
    pub rot: Quat,
    pub center: Vec3,
    pub size: Vec3,
    /// `EnvironmentType` flags.
    pub types: i32,
}

#[derive(Debug, Clone, Default)]
pub struct PrefabChecks {
    pub filters: Vec<TerrainFilter>,
    pub water: Vec<PointCheck>,
    pub anchors: Vec<TerrainAnchor>,
    pub terrain: Vec<PointCheck>,
    pub volumes: Vec<VolumeCheck>,
    /// `BoundsCheck.IsType` values.
    pub bounds: Vec<i32>,
}

#[derive(Debug, Clone, Default)]
pub struct SpawnChecks(pub HashMap<u32, PrefabChecks>);

impl SpawnChecks {
    pub fn get(&self, prefab: u32) -> Option<&PrefabChecks> {
        self.0.get(&prefab)
    }

    pub fn from_json(json: &str) -> Result<Self, crate::Error> {
        let v: Value = serde_json::from_str(json).map_err(|e| format!("spawnchecks.json: {e}"))?;
        let mut out = HashMap::new();
        for p in v.as_array().into_iter().flatten() {
            let Some(id) = p.get("prefabID").and_then(Value::as_u64) else { continue };
            let mut c = PrefabChecks::default();
            for a in p.get("attributes").and_then(Value::as_array).into_iter().flatten() {
                attribute(&mut c, a)?;
            }
            out.insert(id as u32, c);
        }
        Ok(Self(out))
    }
}

fn f(v: &Value, k: &str, default: f32) -> f32 {
    v.get(k).and_then(Value::as_f64).map_or(default, |x| x as f32)
}

fn vec(v: &Value, k: &str) -> Vec3 {
    let o = v.get(k).unwrap_or(&Value::Null);
    Vec3::new(f(o, "x", 0.0), f(o, "y", 0.0), f(o, "z", 0.0))
}

fn flag(v: &Value, k: &str, default: bool) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(default)
}

const ENVIRONMENT: [&str; 13] = [
    "Underground", "Building", "Outdoor", "Elevator", "PlayerConstruction", "TrainTunnels", "UnderwaterLab",
    "Submarine", "BuildingDark", "BuildingVeryDark", "NoSunlight", "SpatiallyAware", "Entrance",
];

fn attribute(c: &mut PrefabChecks, a: &Value) -> Result<(), crate::Error> {
    let pos = vec(a, "$worldPosition");
    match a.get("$type").and_then(Value::as_str) {
        Some("TerrainFilter") => c.filters.push(TerrainFilter {
            pos,
            filter: super::spawns::filter_from_json(a.get("Filter").unwrap_or(&Value::Null))?,
            check_placement_map: flag(a, "CheckPlacementMap", true),
            check_terrain_bounds: flag(a, "CheckTerrainBounds", false),
            check_topology_radius: f(a, "CheckTopologyRadius", 0.0),
        }),
        Some("TerrainAnchor") => c.anchors.push(TerrainAnchor {
            pos,
            extents: f(a, "Extents", 1.0),
            offset: f(a, "Offset", 0.0),
            radius: f(a, "Radius", 0.0),
            slope_scale: f(a, "SlopeScale", 0.0),
        }),
        Some("WaterCheck") => c.water.push(PointCheck { pos, rotate: flag(a, "Rotate", true), extents: 0.0 }),
        Some("TerrainCheck") => {
            c.terrain.push(PointCheck { pos, rotate: flag(a, "Rotate", true), extents: f(a, "Extents", 1.0) })
        }
        Some("EnvironmentVolumeCheck") => {
            let o = a.get("$worldRotation").unwrap_or(&Value::Null);
            let rot = Quat { x: f(o, "x", 0.0), y: f(o, "y", 0.0), z: f(o, "z", 0.0), w: f(o, "w", 1.0) };
            let types = a.get("Type").and_then(Value::as_str).unwrap_or("").split(',').map(str::trim);
            let types = types.filter_map(|t| ENVIRONMENT.iter().position(|n| *n == t)).fold(0, |m, i| m | 1 << i);
            c.volumes.push(VolumeCheck { pos, rot, center: vec(a, "Center"), size: vec(a, "Size"), types });
        }
        Some("BoundsCheck") => c.bounds.push(0),
        _ => {}
    }
    Ok(())
}
