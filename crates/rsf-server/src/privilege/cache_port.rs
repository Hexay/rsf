//! `BaseEntity`'s cached building-privilege lookups (BaseEntity.cs:2478-2560). Breadth pass:
//! unwired; `privilege::lookup` stays what systems call (uncached, as the server's default).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use crate::entity::bounds::world_bounds;
use crate::sim::SimTime;

/// `BaseEntity.cachedBuildingPrivilege` / `…Time` / `…Position`.
#[derive(Component, Debug, Clone, Copy)]
pub struct PrivilegeCache {
    pub privilege: Option<Entity>,
    pub time: f32,
    pub position: Vec3,
}

/// port: BaseEntity.PrivilegeCacheDefaultValue — `isClient`: the server never caches by default.
#[crate::probe::hit]
pub fn privilege_cache_default_value() -> bool {
    false
}

/// port: BaseEntity.IsCacheValid(Single,Single) — set (non-zero) and younger than `duration`.
#[crate::probe::hit]
pub fn is_cache_valid(now: f32, cache_time: f32, duration: f32) -> bool {
    cache_time != 0.0 && now - cache_time < duration
}

/// port: BaseEntity.IsCacheValid(Single,Single,Vector3,Vector3,Boolean) — and at the same position
/// (`Vector3 ==`) unless `ignore_position`.
#[crate::probe::hit]
pub fn is_cache_valid_at(now: f32, cache_time: f32, duration: f32, cached: Vec3, query: Vec3, ignore_position: bool) -> bool {
    if !is_cache_valid(now, cache_time, duration) {
        return false;
    }
    if ignore_position {
        return true;
    }
    let d = cached - query;
    d.x * d.x + d.y * d.y + d.z * d.z < 9.999_999_4e-11
}

/// port: BaseEntity.GetEntityBuildingPrivilege — none on BaseEntity. TODO(exact): the vehicle /
/// entity privilege overrides (`EntityPrivilege`), absent in ours.
#[crate::probe::hit]
pub fn get_entity_building_privilege(_world: &World, _e: Entity) -> Option<Entity> {
    None
}

/// port: BaseEntity.GetNearestBuildingPrivilege(Boolean,Single,Boolean) — the privilege over the
/// world bounds, through the cache when `cached`. TODO(exact): vanilla fills the cache inside
/// `GetBuildingPrivilege(OBB, …)`; ours writes it here.
#[crate::probe::hit]
pub fn get_nearest_building_privilege(world: &mut World, e: Entity, cached: bool, duration: f32, ignore_position: bool) -> Option<Entity> {
    let obb = world_bounds(world, e)?;
    let now = world.resource::<SimTime>().seconds();
    if cached
        && let Some(c) = world.get::<PrivilegeCache>(e)
        && is_cache_valid_at(now, c.time, duration, c.position, obb.position, ignore_position)
    {
        return c.privilege;
    }
    let found = super::lookup::privilege_at(world, &obb, None);
    world.entity_mut(e).insert(PrivilegeCache { privilege: found, time: now, position: obb.position });
    found
}
