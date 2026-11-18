//! The entity events that call `RustNavigation.RebuildTilesInBounds`: `WorldSpaceBounds().ToBounds()`
//! of ores, vehicles and decay entities; `RebuildTilesUnder` (those bounds and the colliders') of
//! junk piles; vehicles' settle rebuilds in `settle`. TODO: `MonumentBlocker`, `BuildingBlock`
//! grade changes.

use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use rsf_nav::build::params::Bounds;

use super::queue::{NavRequests, rebuild_tiles_in_bounds};
use crate::entity::Networkable;
use crate::truth::Prefabs;

/// `OreResourceEntity`/`BaseVehicle.ServerInit`, `DecayEntity.PostInitShared`, `JunkPile.ServerInit`.
const SPAWN_TYPES: &[&str] = &["OreResourceEntity", "BaseVehicle", "DecayEntity", "JunkPile"];
/// `DecayEntity.DoServerDestroy`, `OreResourceEntity.DestroyShared`, `JunkPile.DoServerDestroy`.
const KILL_TYPES: &[&str] = &["DecayEntity", "OreResourceEntity", "JunkPile"];

pub(super) fn is_any(world: &World, e: Entity, types: &[&str]) -> bool {
    let Some(n) = world.get::<Networkable>(e) else { return false };
    world.get_resource::<Prefabs>().and_then(|p| p.get(n.prefab_id)).is_some_and(|i| types.iter().any(|t| i.is(t)))
}

/// port: Rust.Ai.Gen2.Nav.RustNavigation.RebuildTilesUnder
/// The entity's bounds grown by its colliders' (the overlap mask's layers).
#[crate::probe::hit]
fn under(world: &World, e: Entity, b: Bounds) -> Bounds {
    let (Some(n), Some(phys)) = (world.get::<Networkable>(e), world.get_resource::<crate::physics::Physics>()) else { return b };
    let mut b = b;
    for i in super::collect::entity_items(world, &phys.library, e, n.prefab_id) {
        let mut c = Bounds::default();
        c.set_min_max(i.aabb.0, i.aabb.1);
        b.encapsulate(&c);
    }
    b
}

/// `WorldSpaceBounds().ToBounds()`.
pub(super) fn world_bounds(world: &World, e: Entity) -> Option<Bounds> {
    let b = crate::stability::queue::aabb_bounds(world, e)?;
    let v = |p: rsf_physics::Vec3| [p.x, p.y, p.z];
    Some(Bounds { center: v(b.center), extents: v(b.extents) })
}

fn request(world: &mut DeferredWorld, e: Entity) {
    let Some(mut b) = world_bounds(world, e) else { return };
    if is_any(world, e, &["BaseVehicle"]) {
        super::settle::server_init(world, e, b);
    }
    if is_any(world, e, &["JunkPile"]) {
        b = under(world, e, b);
    }
    if let (Some(n), Some(tf)) = (world.get::<Networkable>(e), world.get::<crate::entity::Transform>(e)) {
        tracing::debug!(target: "rsf_server::navbuild", "navbuild request {} prefab {} at {:?} pos {:?} rot {:?} ext {:?}", n.id.0, n.prefab_id, b.center, tf.position, tf.rotation, b.extents);
    }
    rebuild_tiles_in_bounds(world, b);
}

/// port: DecayEntity.QueueNavmeshRebuild — from the spawn types' init (`SPAWN_TYPES`).
#[crate::probe::hit]
pub fn on_spawn(world: &mut DeferredWorld, e: Entity) {
    super::runtime::on_spawn(world, e);
    if world.contains_resource::<NavRequests>() && is_any(world, e, SPAWN_TYPES) {
        request(world, e);
    }
}

/// port: DecayEntity.DoServerDestroy's rebuild — and the other `KILL_TYPES`' destroy.
#[crate::probe::hit]
pub fn on_kill(world: &mut DeferredWorld, e: Entity) {
    super::runtime::on_kill(world, e);
    if world.contains_resource::<NavRequests>() && is_any(world, e, KILL_TYPES) {
        request(world, e);
    }
    if let Some(mut s) = world.get_resource_mut::<super::settle::Settles>() {
        s.remove(&e);
    }
}

/// The spawn requests of the save's entities, which load before the prefab table does: every
/// live requesting entity in uid order, ahead of the queued requests.
pub fn restored_spawns(world: &mut World) {
    let mut q = world.query::<(Entity, &Networkable)>();
    let mut ids: Vec<(u64, Entity)> = q.iter(world).map(|(e, n)| (n.id.0, e)).collect();
    ids.sort_unstable_by_key(|x| x.0);
    let queued = world.get_resource_mut::<NavRequests>().map(|mut r| std::mem::take(&mut r.0)).unwrap_or_default();
    let mut dw = DeferredWorld::from(&mut *world);
    for (_, e) in ids {
        if is_any(&dw, e, SPAWN_TYPES) {
            request(&mut dw, e);
        }
    }
    if let Some(mut r) = world.get_resource_mut::<NavRequests>() {
        r.0.extend(queued);
    }
}
