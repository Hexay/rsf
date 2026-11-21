//! `ReactiveTarget.IsHitOnCollider`: an AutoTurret's hit carries no bone, so the target asks its
//! bone colliders (the bake's bone parts, posed as `target_colliders` poses them) where it landed.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::library::Trs;
use rsf_physics::math::unity::normalize_on_store;

use crate::entity::Networkable;
use crate::entity::bounds::scale_of;
use crate::physics::Physics;
use crate::truth::StringPool;

/// `(ClosestPoint - hit).sqrMagnitude` at most this: 1 cm.
const ON_COLLIDER_SQR: f32 = 0.0001;

/// port: ReactiveTarget.IsHitOnCollider — `bone_name`'s own collider (its GameObject's first)
/// within 1 cm of `hit_position`; false without the bone or its collider.
#[crate::probe::hit]
pub fn is_hit_on_collider(world: &World, e: Entity, hit_position: Vec3, bone_name: &str) -> bool {
    let (Some(phys), Some(net)) = (world.get_resource::<Physics>(), world.get::<Networkable>(e)) else { return false };
    let bone = world.resource::<StringPool>().get(bone_name);
    let lib = &phys.library;
    let parts = super::target_colliders::parts(world, e, lib).unwrap_or_else(|| lib.prefab(net.prefab_id).unwrap_or_default().to_vec());
    let Some(part) = (0..parts.len()).find(|&i| bone != 0 && lib.part_bone(net.prefab_id, i as u32) == Some(bone)).map(|i| &parts[i]) else {
        return false;
    };
    let (at, rot) = crate::entity::child_colliders::pose(world, e);
    let root = Trs { position: at, rotation: normalize_on_store(rot), scale: scale_of(world, e) };
    let Some(geom) = lib.place_part(part, &root, None) else { return false };
    let d = geom.closest_point(hit_position) - hit_position;
    d.dot(d) <= ON_COLLIDER_SQR
}
