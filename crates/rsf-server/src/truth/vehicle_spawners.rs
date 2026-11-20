//! vehiclespawners.json (tools/truth `VehicleSpawnerDump`): each `VehicleSpawner` prefab's
//! fields, `spawnOffset` and `additionalNudgeTrigger` box, local to the spawner's root.

use std::sync::Arc;

use bevy_ecs::prelude::Resource;
use rsf_physics::{Quat, Vec3};
use rustc_hash::FxHashMap;
use serde_json::Value;

use super::Prefabs;
use crate::Error;

pub const FILE: &str = "vehiclespawners.json";

/// `VehicleSpawner.VehicleSpawnerType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnerType {
    Unknown,
    Boats,
    Helicopter,
    Horse,
}

/// A box collider local to the spawner: its transform, then `center` / `size` in that frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalBox {
    pub position: Vec3,
    pub rotation: Quat,
    pub center: Vec3,
    pub size: Vec3,
    pub scale: Vec3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpawnerDef {
    pub kind: SpawnerType,
    pub spawn_nudge_radius: f32,
    pub cleanup_radius: f32,
    pub occupy_radius: f32,
    pub safe_radius: f32,
    /// `GetOccupyLayer()`.
    pub occupy_layer: i32,
    pub spawn_offset: (Vec3, Quat),
    pub nudge: Option<LocalBox>,
    /// `objectsToSpawn`: (message, prefab id).
    pub objects: Vec<(String, u32)>,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct VehicleSpawners(FxHashMap<u32, Arc<SpawnerDef>>);

fn bits(v: &Value) -> f32 {
    v.as_str().and_then(|s| u32::from_str_radix(s, 16).ok()).map_or(f32::NAN, f32::from_bits)
}

fn floats<const N: usize>(v: Option<&Value>) -> Option<[f32; N]> {
    let a = v?.as_array()?;
    (a.len() == N).then(|| std::array::from_fn(|i| bits(&a[i])))
}

fn vec3(v: Option<&Value>) -> Vec3 {
    floats::<3>(v).map_or(Vec3::ZERO, |[x, y, z]| rsf_physics::v3(x, y, z))
}

fn quat(v: Option<&Value>) -> Quat {
    floats::<4>(v).map_or(Quat::IDENTITY, |[x, y, z, w]| Quat { x, y, z, w })
}

fn local_box(c: &Value) -> Option<LocalBox> {
    (c.get("type")?.as_str()? == "BoxCollider").then(|| LocalBox {
        position: vec3(c.get("position")),
        rotation: quat(c.get("rotation")),
        center: vec3(c.get("center")),
        size: vec3(c.get("size")),
        scale: c.get("lossyScale").map_or(rsf_physics::v3(1.0, 1.0, 1.0),|s| vec3(Some(s))),
    })
}

impl VehicleSpawners {
    pub fn from_json(text: &str, prefabs: &Prefabs) -> Result<Self, Error> {
        let root: Value = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
        let mut out = FxHashMap::default();
        for p in root.get("prefabs").and_then(Value::as_array).into_iter().flatten() {
            let (Some(path), Some(offset)) = (p.get("prefab").and_then(Value::as_str), p.get("spawnOffset").filter(|o| !o.is_null())) else { continue };
            let Some(id) = prefabs.id_of(path) else { continue };
            let kind = match p.get("spawnerType").and_then(Value::as_str) {
                Some("Boats") => SpawnerType::Boats,
                Some("Helicopter") => SpawnerType::Helicopter,
                Some("Horse") => SpawnerType::Horse,
                _ => SpawnerType::Unknown,
            };
            let objects = p.get("objectsToSpawn").and_then(Value::as_array).into_iter().flatten().filter_map(|o| {
                let prefab = prefabs.id_of(o.get("prefab")?.as_str()?)?;
                Some((o.get("message")?.as_str()?.to_owned(), prefab))
            });
            let def = SpawnerDef {
                kind,
                spawn_nudge_radius: p.get("spawnNudgeRadius").map_or(6.0, bits),
                cleanup_radius: p.get("cleanupRadius").map_or(10.0, bits),
                occupy_radius: p.get("occupyRadius").map_or(5.0, bits),
                safe_radius: p.get("safeRadius").map_or(10.0, bits),
                occupy_layer: p.get("occupyLayer").and_then(Value::as_i64).unwrap_or(32768) as i32,
                spawn_offset: (vec3(offset.get("position")), quat(offset.get("rotation"))),
                nudge: p.get("nudgeTrigger").and_then(Value::as_array).and_then(|a| a.iter().find_map(local_box)),
                objects: objects.collect(),
            };
            out.insert(id, Arc::new(def));
        }
        Ok(Self(out))
    }

    pub fn get(&self, prefab: u32) -> Option<Arc<SpawnerDef>> {
        self.0.get(&prefab).cloned()
    }
}
