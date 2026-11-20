//! `BaseEntity.FindBoneID(collider.transform)`: the bone a hit collider's GameObject is, from the
//! bake's `.bone` sidecar (truth bones.json; `rsf_physics::library::PartBones`).

use bevy_ecs::prelude::*;
use rsf_physics::ColliderRef;
use rsf_physics::library::{Part, Trs};
use rsf_physics::math::unity::normalize_on_store;

use crate::entity::Networkable;
use crate::entity::bounds::scale_of;
use crate::physics::Physics;
use crate::truth::StringPool;

/// port: BaseEntity.FindBoneID
/// port: Model.FindBoneID
/// port: BoneDictionary.FindBoneID — `e`'s bone that `collider` sits on, else `StringPool.closest`.
/// Gotcha: ours' colliders don't keep their part, so the hit one is matched to a bone part placed
/// the way `entity::colliders` placed it (equal AABB); placements it doesn't redo (body, staged
/// meshes) stay `closest`.
#[crate::probe::hit]
pub fn find_bone_id(world: &World, e: Entity, collider: Option<ColliderRef>) -> u32 {
    let closest = world.resource::<StringPool>().get("closest");
    bone_part(world, e, collider).unwrap_or(closest)
}

fn bone_part(world: &World, e: Entity, collider: Option<ColliderRef>) -> Option<u32> {
    let Some(ColliderRef::Dynamic(h)) = collider else { return None };
    let phys = world.get_resource::<Physics>()?;
    let net = world.get::<Networkable>(e)?;
    let bones = phys.library.bones(net.prefab_id)?;
    let hit = phys.world.dynamic(h).filter(|c| c.owner == crate::entity::colliders::owner(net.id))?.geom.aabb();
    let (at, rot) = crate::entity::child_colliders::pose(world, e);
    let root = Trs { position: at, rotation: normalize_on_store(rot), scale: scale_of(world, e) };
    let door = crate::base::door_colliders::indexed_parts(world, e, &phys.library);
    let all = phys.library.prefab(net.prefab_id).unwrap_or_default();
    let part = |i: u32| -> Option<Part> {
        match &door {
            Some(d) => d.iter().find(|(j, _)| *j == i).map(|(_, p)| p.clone()),
            None => all.get(i as usize).cloned(),
        }
    };
    bones.parts.iter().find(|&&(i, _)| part(i).and_then(|p| phys.library.place_part(&p, &root, None)).is_some_and(|g| g.aabb() == hit)).map(|&(_, b)| b)
}
