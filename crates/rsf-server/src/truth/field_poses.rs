//! `fieldposes.json` (tools/truth BaseFieldDump.FieldPoses): per entity prefab, every serialized
//! Component-typed field (and array element) of the entity's own types, as the target's pose
//! relative to the prefab root (hex bits) and a collider's shape. `WaterPump.WaterResourceLocation`,
//! `MicrophoneStand.IOSubEntitySpawnPos`, `TrainEngine.engineWorldCol`, …

use std::collections::HashMap;

use rsf_physics::{Quat, Vec3};
use serde_json::Value;

use super::world_bounds::{bits, rot, vec};
use crate::Error;

pub const FIELD_POSES_FILE: &str = "fieldposes.json";

#[derive(Debug, Clone, PartialEq)]
pub enum FieldShape {
    None,
    Box { center: Vec3, size: Vec3 },
    Sphere { center: Vec3, radius: f32 },
    /// `direction`: 0 = x, 1 = y, 2 = z.
    Capsule { center: Vec3, radius: f32, height: f32, direction: u8 },
}

/// One field's target component, root-relative.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldPose {
    /// The component's type (`Transform`, `BoxCollider`, …).
    pub kind: String,
    pub path: String,
    pub active_self: bool,
    pub position: Vec3,
    pub rotation: Quat,
    pub lossy_scale: Vec3,
    /// The target collider's, or for another component its GameObject's first collider's.
    pub shape: FieldShape,
}

#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Default)]
pub struct FieldPoses {
    /// prefabID → field → element poses (one for a plain field; `None` = a null reference).
    by_id: HashMap<u32, HashMap<String, Vec<Option<FieldPose>>>>,
}

impl FieldPoses {
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let bad = |m: &str| format!("fieldposes: {m}");
        let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
        let mut by_id = HashMap::new();
        for p in v["prefabs"].as_array().ok_or_else(|| bad("no prefabs"))? {
            let Some(id) = p["prefabID"].as_u64() else { continue };
            let mut fields = HashMap::new();
            for (name, f) in p["fields"].as_object().into_iter().flatten() {
                let poses = match f {
                    Value::Array(a) => a.iter().map(pose).collect::<Result<_, _>>(),
                    one => pose(one).map(|x| vec![x]),
                };
                fields.insert(name.clone(), poses.map_err(|m| bad(&format!("{name}: {m}")))?);
            }
            by_id.insert(id as u32, fields);
        }
        Ok(FieldPoses { by_id })
    }

    /// A plain field's target (`None`: no such field, or a null reference).
    pub fn get(&self, id: u32, field: &str) -> Option<&FieldPose> {
        self.by_id.get(&id)?.get(field)?.first()?.as_ref()
    }

    /// An array field's elements.
    pub fn all(&self, id: u32, field: &str) -> &[Option<FieldPose>] {
        self.by_id.get(&id).and_then(|f| f.get(field)).map_or(&[], Vec::as_slice)
    }
}

fn pose(v: &Value) -> Result<Option<FieldPose>, String> {
    if v.is_null() {
        return Ok(None);
    }
    let path = v["path"].as_str().unwrap_or_default().to_owned();
    let need = |k: &str| vec(&v[k]).ok_or_else(|| format!("{path}: {k}"));
    let shape = match v["collider"].as_str() {
        Some("BoxCollider") => FieldShape::Box { center: need("center")?, size: need("size")? },
        Some("SphereCollider") => FieldShape::Sphere { center: need("center")?, radius: bits(&v["radius"]).ok_or("radius")? },
        Some("CapsuleCollider") => FieldShape::Capsule {
            center: need("center")?,
            radius: bits(&v["radius"]).ok_or("radius")?,
            height: bits(&v["height"]).ok_or("height")?,
            direction: v["direction"].as_u64().unwrap_or(1) as u8,
        },
        _ => FieldShape::None,
    };
    Ok(Some(FieldPose {
        kind: v["type"].as_str().unwrap_or_default().to_owned(),
        active_self: v["activeSelf"].as_bool().unwrap_or(true),
        position: need("localPosition")?,
        rotation: rot(&v["localRotation"]).ok_or_else(|| format!("{path}: localRotation"))?,
        lossy_scale: need("lossyScale")?,
        shape,
        path,
    }))
}
