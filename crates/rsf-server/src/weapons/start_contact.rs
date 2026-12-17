//! A thrown body spawned inside an entity's collider (a C4 thrown from a player standing in a
//! Bradley's turret): PhysX's first step depenetrates it with a contact, so `OnCollisionEnter` runs;
//! a sweep never reports a shape it starts in.

use bevy_ecs::prelude::*;
use rsf_physics::{ColliderRef, Hit, QueryFilter, Vec3 as PVec3};

use crate::physics::Physics;

/// The entity collider (layer in `mask`) the body's sphere at `pos` starts in, as a contact at
/// `pos` facing back along `dir`; owners `skip` (the body, its creator, its ignore entity) excluded.
// TODO(exact): PhysX's contact point and normal (its depenetration) and which of several shapes reports first
pub(super) fn start_contact(world: &World, pos: PVec3, dir: PVec3, radius: f32, mask: i32, skip: [Option<u64>; 3]) -> Option<Hit> {
    let phys = world.resource::<Physics>();
    let mut refs = Vec::new();
    phys.world.overlap_sphere(pos, radius, &QueryFilter::mask(mask), &mut refs);
    refs.into_iter()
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
        .min_by_key(|h| h.owner)
}
