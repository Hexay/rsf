//! EnvironmentVolumes (tools/truth EnvVolumeDump), floats as hex bits: `envvolumes.<size>.<seed>.json`
//! — every volume of the loaded world (scene and spawned entities), sorted by `$place`;
//! `envvolumes.json` — per entity prefab, root-relative. `EnvironmentManager.Check` overlaps the
//! volume's trigger collider on layer 18 (mask 262144) and ORs `type`.

use rsf_physics::{Quat, Vec3};
use serde_json::Value;

use super::world_bounds::{bits, rot, vec};
use crate::Error;

pub fn env_volumes_file(size: u32, seed: u32) -> String {
    format!("envvolumes.{size}.{seed}.json")
}

pub const ENV_VOLUME_PREFABS_FILE: &str = "envvolumes.json";

/// The volume's trigger, in its GameObject's space.
#[derive(Debug, Clone, PartialEq)]
pub enum VolumeCollider {
    Box { center: Vec3, size: Vec3 },
    Sphere { center: Vec3, radius: f32 },
    /// `direction`: 0 = x, 1 = y, 2 = z.
    Capsule { center: Vec3, radius: f32, height: f32, direction: u8 },
    Mesh { mesh: Option<String>, convex: bool },
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnvVolume {
    pub path: String,
    /// `EnvironmentType` flags.
    pub env_type: u32,
    pub network_type: u32,
    pub center: Vec3,
    pub size: Vec3,
    pub is_dynamic: bool,
    pub layer: u8,
    /// `None`: no collider at dump time (an un-Awoken template; UpdateTrigger adds a Center/Size box).
    pub collider: Option<(VolumeCollider, bool)>,
    /// World pose (scene file) or root-relative pose (prefab file); scale is lossy resp. local.
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
    /// Scene file: `isActiveAndEnabled`; prefab file: the GameObject's `activeSelf`.
    pub active: bool,
    /// Scene file: the owning entity's prefab (`None` = static scene volume).
    pub entity: Option<String>,
}

#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Default, PartialEq)]
pub struct EnvVolumes {
    pub volumes: Vec<EnvVolume>,
}

/// Per entity prefab path, its volumes (prefab-relative).
#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Default, PartialEq)]
pub struct EnvVolumePrefabs {
    pub prefabs: Vec<(String, u32, Vec<EnvVolume>)>,
}

impl EnvVolumes {
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let bad = |m: &str| format!("envvolumes: {m}");
        let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
        let volumes = v["volumes"].as_array().ok_or_else(|| bad("no volumes"))?;
        let volumes = volumes.iter().map(|x| volume(x, "position", "rotation", "lossyScale", "$active")).collect::<Result<_, _>>();
        Ok(EnvVolumes { volumes: volumes.map_err(|m: String| bad(&m))? })
    }
}

impl EnvVolumePrefabs {
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let bad = |m: &str| format!("envvolumes.json: {m}");
        let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
        let mut prefabs = Vec::new();
        for p in v["prefabs"].as_array().ok_or_else(|| bad("no prefabs"))? {
            let vols = p["volumes"].as_array().ok_or_else(|| bad("no volumes"))?;
            let vols = vols.iter().map(|x| volume(x, "localPosition", "localRotation", "localScale", "$activeSelf")).collect::<Result<_, _>>();
            let path = p["path"].as_str().unwrap_or_default().to_owned();
            prefabs.push((path, p["prefabID"].as_u64().unwrap_or(0) as u32, vols.map_err(|m: String| bad(&m))?));
        }
        Ok(EnvVolumePrefabs { prefabs })
    }

    pub fn get(&self, prefab_id: u32) -> &[EnvVolume] {
        self.prefabs.iter().find(|p| p.1 == prefab_id).map_or(&[], |p| p.2.as_slice())
    }
}

fn volume(v: &Value, pos: &str, rot_key: &str, scale: &str, active: &str) -> Result<EnvVolume, String> {
    let path = v["$path"].as_str().unwrap_or_default().to_owned();
    let need = |k: &str| vec(&v[k]).ok_or_else(|| format!("{path}: {k}"));
    let collider = match &v["collider"] {
        Value::Null => None,
        c => Some((collider(c).ok_or_else(|| format!("{path}: collider"))?, c["enabled"].as_bool().unwrap_or(false))),
    };
    Ok(EnvVolume {
        env_type: v["type"].as_u64().unwrap_or(0) as u32,
        network_type: v["networkType"].as_u64().unwrap_or(0) as u32,
        center: need("center")?,
        size: need("size")?,
        is_dynamic: v["isDynamic"].as_bool().unwrap_or(false),
        layer: v["layer"].as_u64().unwrap_or(0) as u8,
        collider,
        position: need(pos)?,
        rotation: rot(&v[rot_key]).ok_or_else(|| format!("{path}: {rot_key}"))?,
        scale: need(scale)?,
        active: v[active].as_bool().unwrap_or(false),
        entity: v["$entity"].as_str().map(str::to_owned),
        path,
    })
}

fn collider(c: &Value) -> Option<VolumeCollider> {
    Some(match c["type"].as_str()? {
        "BoxCollider" => VolumeCollider::Box { center: vec(&c["center"])?, size: vec(&c["size"])? },
        "SphereCollider" => VolumeCollider::Sphere { center: vec(&c["center"])?, radius: bits(&c["radius"])? },
        "CapsuleCollider" => VolumeCollider::Capsule {
            center: vec(&c["center"])?,
            radius: bits(&c["radius"])?,
            height: bits(&c["height"])?,
            direction: c["direction"].as_u64()? as u8,
        },
        "MeshCollider" => VolumeCollider::Mesh { mesh: c["mesh"].as_str().map(str::to_owned), convex: c["convex"].as_bool()? },
        _ => return None,
    })
}
