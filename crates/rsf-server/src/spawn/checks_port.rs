//! SpawnHandler.CheckBounds and the spawn point instance notifications. Breadth pass: unwired.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, QueryFilter, Vec3 as PVec3, v3};

use crate::math::unity::rotate;

fn scale(a: PVec3, b: PVec3) -> PVec3 {
    v3(a.x * b.x, a.y * b.y, a.z * b.z)
}

/// port: SpawnHandler.CheckBounds(GameObject,Vector3,Quaternion,Vector3,LayerMask) — `prefab`
/// None = no GameObject (true); a BaseEntity's scaled bounds box must hit nothing on `mask`.
#[crate::probe::hit]
pub fn check_bounds_mask(world: &World, prefab: Option<u32>, pos: PVec3, rot: Quat, s: PVec3, mask: i32) -> bool {
    let Some(prefab) = prefab else { return true };
    if mask != 0 {
        let bounds = world.get_resource::<crate::truth::Prefabs>().and_then(|p| p.get(prefab)).and_then(|i| i.bounds);
        if let (Some(b), Some(phys)) = (bounds, world.get_resource::<crate::physics::Physics>()) {
            let center = pos + rotate(rot, scale(b.center, s));
            if phys.world.check_box(center, scale(b.extents, s), rot, &QueryFilter::mask(mask)) {
                return false;
            }
        }
    }
    true
}

/// port: SpawnHandler.CheckBounds(GameObject,Vector3,Quaternion,Vector3) — the handler's `BoundsCheckMask`.
#[crate::probe::hit]
pub fn check_bounds(world: &World, prefab: Option<u32>, pos: PVec3, rot: Quat, s: PVec3) -> bool {
    check_bounds_mask(world, prefab, pos, rot, s, handler_mask(world))
}

/// `SpawnHandler.BoundsCheckMask`.
pub fn handler_mask(world: &World) -> i32 {
    world.get_resource::<crate::populate::Spawner>().map_or(0, |s| s.handler.settings.bounds_check_mask as i32)
}

/// port: SpawnHandler.Spawn(Prefab,Vector3,Quaternion) — bounds-checked at scale one, then
/// `Prefab.SpawnEntity` + `Spawn`.
#[crate::probe::hit]
pub fn spawn(world: &mut World, prefab: u32, pos: PVec3, rot: Quat) -> Option<Entity> {
    if !check_bounds(world, Some(prefab), pos, rot, v3(1.0, 1.0, 1.0)) {
        return None;
    }
    prefab_spawn_entity(world, prefab, pos, rot, true)
}

/// port: Prefab.SpawnEntity — `Manager.CreateEntity(Name, pos, rot, active)`.
#[crate::probe::hit]
pub fn prefab_spawn_entity(world: &mut World, prefab: u32, pos: PVec3, rot: Quat, _active: bool) -> Option<Entity> {
    // TODO(exact): CreateEntity without Spawn (ours spawns in one call); `active` false not modelled
    crate::entity::spawn::create_entity_rotated(world, prefab, crate::math::Vec3::new(pos.x, pos.y, pos.z), rot)
}

/// port: SpawnHandler.SpawnIndividualTick — one pass over `SpawnIndividuals` (prefab, position,
/// rotation) once `spawn.respawn_individuals` and the tick are on.
#[crate::probe::hit]
pub fn spawn_individual_tick(world: &mut World, spawn_tick: bool, respawn_individuals: bool, individuals: &[(u32, PVec3, Quat)]) {
    if !spawn_tick || !respawn_individuals {
        return;
    }
    // TODO(exact): the coroutine's waitForSeconds(spawn.tick_individuals) and per-spawn end-of-frame yields
    for &(prefab, pos, rot) in individuals {
        spawn(world, prefab, pos, rot);
    }
}

/// port: SpawnHandler.IsInSafeZone — a trigger collider holding `pos` (its bounds contain it and
/// `ClosestPoint` is within 0.01 m).
#[crate::probe::hit]
pub fn is_in_safe_zone(world: &World, pos: PVec3) -> bool {
    use crate::world::safe_zones::{SafeZones, Shape};
    let Some(zones) = world.get_resource::<SafeZones>() else { return false };
    zones.0.iter().any(|z| match z.shape {
        // TODO(exact): `collider.bounds` (world AABB) test before ClosestPoint; ours tests the shape only
        Shape::Sphere(_) => crate::math::unity::sqr_magnitude(pos - z.center) <= z.radius * z.radius,
        Shape::Box(b) => rsf_physics::vanilla::Obb::new(z.position, z.lossy_scale, z.rotation, b).contains(pos),
    })
}

/// A `SpawnPointInstance`'s state.
#[derive(Debug, Clone, Copy, Default)]
pub struct SpawnPointInstance {
    pub notified: bool,
    /// `parentSpawnPointUser` (the group or population) is set.
    pub has_user: bool,
    /// `parentSpawnPoint` is set.
    pub has_point: bool,
}

/// Who `Notify` / `Retire` reach: (user's `ObjectSpawned`, point's `ObjectSpawned`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Notified {
    pub user: bool,
    pub point: bool,
}

/// port: SpawnPointInstance.Notify — once: the user's then the point's `ObjectSpawned`.
#[crate::probe::hit]
pub fn notify(i: &mut SpawnPointInstance) -> Notified {
    let mut n = Notified::default();
    if !i.notified {
        n.user = i.has_user;
        n.point = i.has_point;
        i.notified = true;
    }
    n
}

/// port: SpawnPointInstance.OnDestroy — `Retire` unless the application is quitting.
#[crate::probe::hit]
pub fn on_destroy(world: &mut World, e: Entity, quitting: bool) {
    if !quitting {
        crate::spawn_group::retire(world, e);
    }
}
