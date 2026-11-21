//! `IsOutside`: whether a decay entity is under open sky (inside decays at
//! `decay.upkeep_inside_decay_scale`).

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3, v3};

use crate::building::Block;
use crate::building::geom::{magnitude, normalized};
use crate::physics::Physics;

/// `BaseEntity.IsOutside`'s linecast mask.
const OUTSIDE_MASK: i32 = 161_546_513;

/// port: BuildingBlock.IsOutside
/// port: BaseEntity.IsOutside()
#[crate::probe::hit]
pub fn is_outside(world: &World, e: Entity) -> bool {
    let Some(phys) = world.get_resource::<Physics>() else {
        return true;
    };
    if world.get::<Block>(e).is_some() {
        return block_is_outside(world, phys, e);
    }
    let Some(p) = crate::entity::bounds::world_bounds(world, e)
        .map(|o| o.position)
        .or_else(|| crate::entity::bounds::position(world, e))
    else {
        return true;
    };
    is_outside_at(world, phys, Some(e), p)
}

/// port: BuildingBlock.IsOutside — any of five upward-leaning rays from
/// `decay.outside_test_range` away reaches the pivot without crossing a Construction collider.
#[crate::probe::hit]
fn block_is_outside(world: &World, phys: &Physics, e: Entity) -> bool {
    let range = world
        .resource::<crate::config::ServerConfig>()
        .upkeep
        .outside_test_range;
    let Some(pivot) = crate::entity::bounds::position(world, e) else {
        return true;
    };
    let offsets = [
        v3(0.0, 1.0, 0.0),
        normalized(v3(1.0, 1.0, 0.0)),
        normalized(v3(-1.0, 1.0, 0.0)),
        normalized(v3(0.0, 1.0, 1.0)),
        normalized(v3(0.0, 1.0, -1.0)),
    ];
    let filter = QueryFilter::mask(rsf_physics::layers::mask::CONSTRUCTION);
    offsets.iter().any(|&o| {
        phys.world
            .raycast(pivot + o * range, -o, range - 0.5, &filter)
            .is_none()
    })
}

/// `BaseEntity.IsOutside(Vector3)` for `e` at `p`; outside without physics.
pub fn is_outside_at_point(world: &World, e: Entity, p: Vec3) -> bool {
    world
        .get_resource::<Physics>()
        .is_none_or(|phys| is_outside_at(world, phys, Some(e), p))
}

/// `BaseEntity.IsOutside(Vector3)` for an entity with no colliders in the world (a dormant save
/// record): every hit is a roof.
pub fn is_outside_point(world: &World, p: Vec3) -> bool {
    world
        .get_resource::<Physics>()
        .is_none_or(|phys| is_outside_at(world, phys, None, p))
}

/// port: BaseEntity.IsOutside(Vector3) — a linecast down from 100 m above (at least 1 m over the
/// terrain); a hit on anything but the entity itself is a roof.
#[crate::probe::hit]
fn is_outside_at(world: &World, phys: &Physics, e: Option<Entity>, p: Vec3) -> bool {
    let mut from = p + v3(0.0, 100.0, 0.0);
    from.y = from.y.max(phys.world.terrain_height(from.x, from.z) + 1.0);
    let d = p - from;
    let len = magnitude(d);
    if len <= 0.0 {
        return true;
    }
    let Some(hit) = phys
        .world
        .raycast(from, normalized(d), len, &QueryFilter::mask(OUTSIDE_MASK))
    else {
        return true;
    };
    e.is_some() && crate::building::vis::entity_of(world, hit.owner) == e
}
