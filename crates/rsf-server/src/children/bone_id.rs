//! `BaseEntity.FindBoneID(collider.transform)`: the bone a hit collider's GameObject is, from the
//! bake's `.bone` sidecar (truth bones.json; `rsf_physics::library::PartBones`).

use bevy_ecs::prelude::*;
use rsf_physics::library::Trs;
use rsf_physics::math::unity::normalize_on_store;
use rsf_physics::{Aabb, ColliderRef};

use crate::entity::bounds::scale_of;
use crate::entity::{NetId, Networkable};
use crate::physics::Physics;
use crate::truth::StringPool;

/// A hit collider as DoStick gets it: its owner's net id and world bounds (`Collider.bounds`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitCollider {
    pub owner: u64,
    pub bounds: Aabb,
}

impl HitCollider {
    /// A query hit's collider: entity colliders only (the terrain, statics and triggers have no bone).
    pub fn of(world: &World, c: ColliderRef) -> Option<HitCollider> {
        let ColliderRef::Dynamic(h) = c else { return None };
        let d = world.get_resource::<Physics>()?.world.dynamic(h)?;
        Some(HitCollider { owner: d.owner, bounds: d.geom.aabb() })
    }
}

/// The probe's Collider (or bone Transform: its collider) arg: `{entity, min, max}` (tools/tap
/// ProbeValue), null without one.
impl crate::vector::FromValue for HitCollider {
    fn from_value(a: &serde_json::Value) -> Option<Self> {
        let v = |k: &str| a.get(k).and_then(rsf_physics::Vec3::from_value);
        // a collider on no entity: owner 0 matches none (`closest`)
        let owner = a.get("entity").and_then(serde_json::Value::as_u64).unwrap_or(0);
        Some(HitCollider { owner, bounds: Aabb { min: v("min")?, max: v("max")? } })
    }
}

/// Squared distance between two boxes' corners.
fn apart(a: &Aabb, b: &Aabb) -> f32 {
    let (m, x) = (a.min - b.min, a.max - b.max);
    m.dot(m) + x.dot(x)
}

/// port: BaseEntity.FindBoneID
/// port: Model.FindBoneID
/// port: BoneDictionary.FindBoneID — `e`'s bone that `collider` sits on, else `StringPool.closest`.
/// Gotcha: ours' colliders don't keep their part: the hit is the active part placed (as
/// `entity::colliders` places it) nearest its bounds; other placements (body, staged meshes) and
/// another entity's collider stay `closest`.
#[crate::probe::hit]
pub fn find_bone_id(world: &World, e: Entity, bone_transform: Option<HitCollider>) -> u32 {
    let closest = world.resource::<StringPool>().get("closest");
    bone_part(world, e, bone_transform).unwrap_or(closest)
}

fn bone_part(world: &World, e: Entity, collider: Option<HitCollider>) -> Option<u32> {
    let hit = collider?;
    let phys = world.get_resource::<Physics>()?;
    let net = world.get::<Networkable>(e).filter(|n| n.id == NetId(hit.owner))?;
    phys.library.bones(net.prefab_id)?;
    let (at, rot) = crate::entity::child_colliders::pose(world, e);
    let root = Trs { position: at, rotation: normalize_on_store(rot), scale: scale_of(world, e) };
    let parts = match crate::base::door_colliders::indexed_parts(world, e, &phys.library) {
        Some(d) => d,
        None => phys.library.prefab(net.prefab_id).unwrap_or_default().iter().cloned().enumerate().map(|(i, p)| (i as u32, p)).collect(),
    };
    let mut best: Option<(u32, f32)> = None;
    for (i, p) in &parts {
        let Some(g) = phys.library.place_part(p, &root, None) else { continue };
        let d = apart(&g.aabb(), &hit.bounds);
        if best.is_none_or(|(_, b)| d < b) {
            best = Some((*i, d));
        }
    }
    phys.library.part_bone(net.prefab_id, best?.0)
}
