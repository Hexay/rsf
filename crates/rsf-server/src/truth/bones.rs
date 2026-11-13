//! `bones.json` (tools/truth BoneDump.cs): entity prefabs' `Model` bones in prefab-root space, for
//! `BaseEntity.SetParent` onto a bone. Rest poses: the server animates no skeleton here.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};
use serde_json::Value;

/// A transform's pose in its prefab root's space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub pos: Vec3,
    pub rot: Quat,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelBones {
    /// The `Model`'s own transform: `BoneDictionary.FindBone`'s fallback.
    pub model: Pose,
    /// `StringPool` id → (the id `SetParent` keeps, pose): `ReparentToTargetBone` already applied.
    pub by_id: HashMap<u32, (u32, Pose)>,
}

/// Prefab id → its model's bones; empty without bones.json.
#[derive(Resource, Debug, Default)]
pub struct Bones(pub HashMap<u32, ModelBones>);

impl ModelBones {
    /// port: Model.FindBone(StringPool.Get(id)) + SetParent's `ReparentToTargetBone` redirect.
    #[crate::probe::hit]
    pub fn find(&self, id: u32) -> (u32, Pose) {
        self.by_id.get(&id).copied().unwrap_or((id, self.model))
    }
}

fn pose(v: &Value) -> Option<Pose> {
    let f = |o: &Value, k: &str| o.get(k).and_then(Value::as_f64).map(|x| x as f32);
    let (p, r) = (v.get("position")?, v.get("rotation")?);
    Some(Pose {
        pos: v3(f(p, "x")?, f(p, "y")?, f(p, "z")?),
        rot: Quat { x: f(r, "x")?, y: f(r, "y")?, z: f(r, "z")?, w: f(r, "w")? },
    })
}

pub fn parse(v: &Value) -> Bones {
    let mut out = HashMap::new();
    for rec in v.as_array().into_iter().flatten() {
        let (Some(id), Some(model)) = (rec.get("prefabID").and_then(Value::as_u64), rec.get("model").and_then(pose)) else { continue };
        let mut by_id = HashMap::new();
        for b in rec.get("bones").and_then(Value::as_array).into_iter().flatten() {
            let (Some(hash), Some(at)) = (b.get("hash").and_then(Value::as_u64), pose(b)) else { continue };
            let target = b.get("targetHash").and_then(Value::as_u64).filter(|&t| t != 0).zip(b.get("targetPose").and_then(pose));
            let found = target.map_or((hash as u32, at), |(t, p)| (t as u32, p));
            // BoneDictionary keeps a name's first transform.
            by_id.entry(hash as u32).or_insert(found);
        }
        out.insert(id as u32, ModelBones { model, by_id });
    }
    Bones(out)
}

/// `<rsf.truth>/bones.json`, read once on first use (absent: no bones, a bone is the root).
pub fn get(world: &mut World) -> &Bones {
    if world.get_resource::<Bones>().is_none() {
        let path = world.resource::<crate::config::ServerConfig>().truth.join("bones.json");
        let bones = match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
            Ok(v) => parse(&v),
            Err(e) => {
                tracing::warn!("bones: {}: {e} — SetParent onto a bone uses the parent's root", path.display());
                Bones::default()
            }
        };
        world.insert_resource(bones);
    }
    world.resource::<Bones>()
}
