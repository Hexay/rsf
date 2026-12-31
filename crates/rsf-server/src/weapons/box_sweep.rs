//! A thrown cassette recorder's collider in the swept stand-in for its Rigidbody (`flight`).

use bevy_ecs::prelude::*;
use rsf_physics::layers::layer;
use rsf_physics::library::PartShape;
use rsf_physics::{ColliderRef, Hit, QueryFilter, Vec3 as PVec3};

use crate::entity::Networkable;
use crate::entity::bounds::transform_rotation;
use crate::physics::Physics;

/// The nearest hit of a recorder's own box swept along `dir`: a corner meets the ground before its
/// middle reaches the entity beside it. `None` for any other body: one that comes to rest would stay
/// up on its corner, for want of the turn PhysX gives it.
pub(super) fn first_hit(world: &World, e: Entity, pos: PVec3, dir: PVec3, len: f32, mask: i32, skip: [Option<u64>; 3]) -> Option<Hit> {
    if !crate::deployable::media::recorder::is_recorder(world, e) {
        return None;
    }
    let physics = world.resource::<Physics>();
    let id = world.get::<Networkable>(e)?.prefab_id;
    let [part] = physics.library.prefab(id)? else { return None };
    let PartShape::Box { center, size } = part.shape else { return None };
    if !part.chain.is_empty() {
        return None;
    }
    let scale = physics.library.root_scale(id);
    let sized = |v: PVec3| rsf_physics::v3(v.x * scale.x, v.y * scale.y, v.z * scale.z);
    let rotation = transform_rotation(world, e);
    let mut hits = Vec::new();
    // TODO(exact): a box landing flat gets a contact point up to about a centimetre inside the surface (`narrow::box_cast`)
    let at = pos + rotation.rotate(sized(center));
    physics.world.box_cast_all(at, sized(size) * 0.5, dir, rotation, len, &QueryFilter::mask(mask), &mut hits);
    hits.into_iter()
        .filter(|h| physics.game().verify(h, at, None) && (h.owner == 0 || !skip.contains(&Some(h.owner))))
        .min_by(|a, b| a.distance.total_cmp(&b.distance))
        .map(|h| on_triangle(physics, h))
}

/// A terrain hit with its triangle's normal, a corner contact's in PhysX: the sweep's comes from two all but touching points.
fn on_triangle(physics: &Physics, h: Hit) -> Hit {
    if h.collider != ColliderRef::Terrain {
        return h;
    }
    let terrain = QueryFilter::mask(1 << layer::TERRAIN);
    let ground = physics.world.raycast(h.point + PVec3::UP * 0.1, -PVec3::UP, 0.2, &terrain).filter(|g| g.collider == ColliderRef::Terrain);
    Hit { normal: ground.map_or(h.normal, |g| g.normal), ..h }
}
