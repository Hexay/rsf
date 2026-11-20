//! `Door.ReparentDisabledExplosives`: an explosive stuck on a bone under a collider root the flag
//! change deactivated moves to the door's nearest active collider's bone (bake `.bone` sidecar).

use bevy_ecs::prelude::*;
use rsf_physics::library::{BUSY_ROOT, CLOSED_ROOT, Trs};
use rsf_physics::math::unity::normalize_on_store;
use rsf_physics::{Aabb, Vec3, v3};

use super::flags::{self, BUSY, OPEN};
use crate::entity::bounds::{scale_of, world_bounds};
use crate::entity::net_cached::with_query;
use crate::entity::{NetId, Networkable};
use crate::physics::Physics;
use crate::truth::StringPool;
use crate::weapons::explosive::Explosive;
use crate::weapons::world_object::Parented;

/// `Bounds.SqrDistance`: 0 inside.
fn sqr_distance(b: &Aabb, p: Vec3) -> f32 {
    let d = |lo: f32, hi: f32, x: f32| if x < lo { lo - x } else if x > hi { x - hi } else { 0.0 };
    let v = v3(d(b.min.x, b.max.x, p.x), d(b.min.y, b.max.y, p.y), d(b.min.z, b.max.z, p.z));
    v.dot(v)
}

/// The door's stuck explosives, in net id order (vanilla's `children` list: attach order).
fn stuck(world: &mut World, door: Entity) -> Vec<(Entity, u32)> {
    let mut v = with_query::<(Entity, &Networkable, &Parented), With<Explosive>, _>(world, |q, w| {
        q.iter(w).filter(|(_, _, p)| p.parent == door).map(|(e, n, p)| (n.id, e, p.bone)).collect::<Vec<(NetId, Entity, u32)>>()
    });
    v.sort_unstable_by_key(|(id, _, _)| *id);
    v.into_iter().map(|(_, e, b)| (e, b)).collect()
}

/// port: Door.ReparentDisabledExplosives — after `UpdateColliderStates`: each stuck explosive whose
/// bone sits under a now inactive root (closed: Open or Busy; busy: not Busy) goes, world pose
/// kept, to the bone of the door's active collider nearest its bounds centre (`closest` without one).
#[crate::probe::hit]
pub fn reparent_disabled_explosives(world: &mut World, e: Entity) {
    let Some(phys) = world.get_resource::<Physics>().cloned() else { return };
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(bones) = phys.library.bones(prefab).filter(|b| !b.roots.is_empty()) else { return };
    let f = flags::get(world, e);
    let off = |r: u8| (r & CLOSED_ROOT != 0 && f & (OPEN | BUSY) != 0) || (r & BUSY_ROOT != 0 && f & BUSY == 0);
    let disabled: Vec<Entity> = stuck(world, e).into_iter().filter(|(_, b)| bones.roots.iter().any(|&(h, r)| h == *b && off(r))).map(|(c, _)| c).collect();
    if disabled.is_empty() {
        return;
    }
    let (at, rot) = crate::entity::child_colliders::pose(world, e);
    let root = Trs { position: at, rotation: normalize_on_store(rot), scale: scale_of(world, e) };
    let parts: Vec<(u32, Aabb)> = super::door_colliders::indexed_parts(world, e, &phys.library)
        .unwrap_or_default()
        .iter()
        .filter_map(|(i, p)| Some((*i, phys.library.place_part(p, &root, None)?.aabb())))
        .collect();
    let closest = world.resource::<StringPool>().get("closest");
    for c in disabled {
        let Some(centre) = world_bounds(world, c).map(|b| b.position) else { continue };
        let mut best: Option<(u32, f32)> = None;
        for (i, b) in &parts {
            let d = sqr_distance(b, centre);
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((*i, d));
            }
        }
        // no active collider: SetParent(this) keeps bone 0
        let bone = best.map_or(0, |(i, _)| phys.library.part_bone(prefab, i).unwrap_or(closest));
        crate::children::parenting::set_parent(world, c, Some(e), bone, true, true);
    }
}
