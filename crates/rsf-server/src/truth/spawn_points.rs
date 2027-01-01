//! `spawnpoints.<size>.<seed>.json` (tools/truth SpawnPointDump): `BaseSpawnPoint.spawnPoints`, the
//! typed spawn point registry, per type in list order, at boot (before `SpawnHandler.InitialSpawn`)
//! and at dump time.

use rsf_physics::{Quat, Vec3};
use serde_json::Value;

use super::world_bounds::{rot, vec};
use crate::Error;

pub fn spawn_points_file(size: u32, seed: u32) -> String {
    format!("spawnpoints.{size}.{seed}.json")
}

/// `RadialSpawnPoint`'s serialized position/rotation settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Radial {
    pub radius: f32,
    pub y_offset: Option<(f32, f32)>,
    /// (enabled, min, max) per axis x, y, z.
    pub rotation: [(bool, f32, f32); 3],
}

/// One registered point: `GenericSpawnPoint` fields (`SpaceCheckingSpawnPoint`/`VehicleSpawnPoint`
/// add the bounds check), or a `RadialSpawnPoint`.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnPoint {
    /// `$type`: GenericSpawnPoint, SpaceCheckingSpawnPoint, VehicleSpawnPoint or RadialSpawnPoint.
    pub kind: String,
    pub path: String,
    pub position: Vec3,
    pub rotation: Quat,
    pub player_check_margin: f32,
    pub drop_to_ground: bool,
    pub random_rot: bool,
    pub random_rot_snap_degrees: f32,
    pub spawn_effect: Option<String>,
    /// (useCustomBoundsCheckMask, customBoundsCheckMask, customBoundsCheckScale); `None` below SpaceCheckingSpawnPoint.
    pub bounds_check: Option<(bool, i32, f32)>,
    pub radial: Option<Radial>,
}

/// One `SpawnPointType`'s list (`Tugboat`, `Motorbike`, `Bicycle`; `Normal` never registers).
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnPointList {
    pub kind: String,
    pub points: Vec<Option<SpawnPoint>>,
}

#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Default, PartialEq)]
pub struct SpawnPointRegistry {
    pub boot: Vec<SpawnPointList>,
    pub now: Vec<SpawnPointList>,
}

impl SpawnPointRegistry {
    /// port: ConvarControlledSpawnPointPopulation.TryGetSpawnPoints — the boot list of `kind`.
    #[crate::probe::hit]
    pub fn points(&self, kind: &str) -> Option<&[Option<SpawnPoint>]> {
        self.boot.iter().find(|l| l.kind == kind).map(|l| l.points.as_slice())
    }

    pub fn from_json(text: &str) -> Result<Self, Error> {
        Self::of(&serde_json::from_str(text).map_err(|e| format!("spawnpoints: {e}"))?)
    }

    pub fn of(v: &Value) -> Result<Self, Error> {
        let bad = |m: &str| format!("spawnpoints: {m}");
        Ok(SpawnPointRegistry { boot: lists(&v["boot"]).map_err(|m| bad(&m))?, now: lists(&v["now"]).map_err(|m| bad(&m))? })
    }
}

fn lists(v: &Value) -> Result<Vec<SpawnPointList>, String> {
    let Some(a) = v.as_array() else { return Ok(Vec::new()) };
    a.iter()
        .map(|l| {
            let points = l["points"].as_array().ok_or("no points")?.iter().map(point).collect::<Result<_, _>>()?;
            Ok(SpawnPointList { kind: l["type"].as_str().unwrap_or_default().to_owned(), points })
        })
        .collect()
}

fn point(p: &Value) -> Result<Option<SpawnPoint>, String> {
    if p.is_null() {
        return Ok(None);
    }
    let f = |k: &str| p[k].as_f64().map(|x| x as f32);
    let b = |k: &str| p[k].as_bool().unwrap_or(false);
    let path = p["$path"].as_str().unwrap_or_default().to_owned();
    let kind = p["$type"].as_str().unwrap_or_default().to_owned();
    let bounds_check = f("customBoundsCheckScale")
        .map(|scale| (b("useCustomBoundsCheckMask"), p["customBoundsCheckMask"].as_i64().unwrap_or(0) as i32, scale));
    let radial = f("radius").map(|radius| Radial {
        radius,
        y_offset: b("randomYAxisOffsetEnabled").then(|| (f("yAxisOffsetMin").unwrap_or(0.0), f("yAxisOffsetMax").unwrap_or(0.0))),
        rotation: ["x", "y", "z"].map(|a| {
            (b(&format!("{a}RotationEnabled")), f(&format!("{a}RotationMin")).unwrap_or(-180.0), f(&format!("{a}RotationMax")).unwrap_or(180.0))
        }),
    });
    Ok(Some(SpawnPoint {
        position: vec(&p["position"]).ok_or_else(|| format!("{path}: position"))?,
        rotation: rot(&p["rotation"]).ok_or_else(|| format!("{path}: rotation"))?,
        player_check_margin: f("playerCheckMargin").unwrap_or(2.0),
        drop_to_ground: b("dropToGround"),
        random_rot: b("randomRot"),
        random_rot_snap_degrees: f("randomRotSnapDegrees").unwrap_or(1.0),
        spawn_effect: p["spawnEffect"].as_str().map(str::to_owned),
        bounds_check,
        radial,
        kind,
        path,
    }))
}
