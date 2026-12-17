//! A thrown body spawned inside entity colliders (a C4 thrown from a player standing in a
//! Bradley's turret): PhysX's first step depenetrates it with a contact per overlapped shape, so
//! `OnCollisionEnter` runs once per shape; a sweep never reports a shape it starts in.

use bevy_ecs::prelude::*;
use rsf_physics::{ColliderRef, Hit, QueryFilter, Vec3 as PVec3};

use crate::physics::Physics;

/// The entity colliders (layer in `mask`) the body's sphere at `pos` starts in, one contact each at
/// `pos` facing back along `dir`, by owner net id; owners `skip` (the body, its creator, its
/// ignore entity) excluded. With `+rsf.physx 1` PhysX's own reports stand in (`physx::thrown`).
// TODO(exact): sphere path only: PhysX's contact point and normal per shape (its box-vs-shape
// depenetration) and its report order
pub(super) fn start_contacts(world: &World, pos: PVec3, dir: PVec3, radius: f32, mask: i32, skip: [Option<u64>; 3]) -> Vec<Hit> {
    let phys = world.resource::<Physics>();
    let mut refs = Vec::new();
    phys.world.overlap_sphere(pos, radius, &QueryFilter::mask(mask), &mut refs);
    let mut hits: Vec<Hit> = refs
        .into_iter()
        .filter_map(|r| {
            let ColliderRef::Dynamic(h) = r else { return None };
            let c = phys.world.dynamic(h)?;
            (c.owner != 0 && !skip.contains(&Some(c.owner))).then_some(Hit {
                distance: 0.0,
                point: pos,
                normal: -dir,
                collider: r,
                layer: c.layer,
                owner: c.owner,
                triangle: None,
            })
        })
        .collect();
    hits.sort_by_key(|h| h.owner);
    hits
}
