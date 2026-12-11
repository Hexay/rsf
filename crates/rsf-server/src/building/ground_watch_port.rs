//! `GroundWatch` statics and the cached-ground property (GroundWatch.cs:24-75). Breadth pass:
//! unwired; `building::ground_watch` holds the live neighbour check.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::Block;
use super::ground_watch::on_physics_neighbour_changed;
use crate::entity::bounds::world_bounds;
use crate::weapons::explosive::radius::vis_entities;

/// `PhysicsChanged(GameObject)`'s `Vis.Entities` mask.
const PHYSICS_CHANGED_MASK: i32 = 136_481_024;

/// `GroundWatch.cachedGround`: the combat entity the last radius check stood on.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CachedGround(pub Option<Entity>);

/// port: GroundWatch.get_cachedGround
#[crate::probe::hit]
pub fn cached_ground(world: &World, e: Entity) -> Option<Entity> {
    world.get::<CachedGround>(e).and_then(|c| c.0)
}

/// port: GroundWatch.set_cachedGround
#[crate::probe::hit]
pub fn set_cached_ground(world: &mut World, e: Entity, ground: Option<Entity>) {
    if let Ok(mut em) = world.get_entity_mut(e) {
        em.insert(CachedGround(ground));
    }
}

/// port: GroundWatch.PhysicsChanged(Vector3,Single,Int32) — every live non-building-block entity
/// in the sphere re-checks its ground (`OnPhysicsNeighbourChanged`), in `Vis.Entities` order.
#[crate::probe::hit]
pub fn physics_changed_at(world: &mut World, origin: Vec3, radius: f32, layer_mask: i32) {
    for e in vis_entities(world, origin, radius, layer_mask) {
        if world.get_entity(e).is_err() || world.get::<Block>(e).is_some() {
            continue;
        }
        on_physics_neighbour_changed(world, e);
    }
}

/// port: GroundWatch.PhysicsChanged(GameObject) — around the object's collider bounds (centre,
/// `|extents| + 1`); nothing without a collider.
/// TODO(exact): `GetComponent<Collider>().bounds` (the root collider's AABB); ours uses the
/// entity's world bounds OBB.
#[crate::probe::hit]
pub fn physics_changed(world: &mut World, obj: Option<Entity>) {
    let Some(obj) = obj else { return };
    let Some(b) = world_bounds(world, obj) else { return };
    physics_changed_at(world, b.position, crate::math::unity::magnitude(b.extents) + 1.0, PHYSICS_CHANGED_MASK);
}
