//! `BaseVehicle`'s navmesh settle rebuilds: a vehicle that moved more than 1 m starts
//! `InvokeRepeating(CheckNavmeshSettled, 1, 0.25)`; once it has not moved for 1 s it rebuilds its
//! old bounds, then its new ones. TransformChanged runs from `NetworkPositionTick` in vanilla;
//! ours compares positions once per frame end.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use rsf_nav::build::params::Bounds;

use super::hooks::world_bounds;
use super::queue::rebuild_tiles_in_bounds;
use crate::determinism::start::time;
use crate::entity::Transform;
use crate::entity::invoke_handler::{cancel_invoke, invoke_randomized};
use crate::math::Vec3;

pub const CHECK: &str = "BaseVehicle.CheckNavmeshSettled";

struct Settle {
    last_position: Vec3,
    moved_at: f32,
    bounds: Bounds,
    pending: bool,
}

/// Per live vehicle: `lastPosition`, `lastNavmeshMoveTime`, `lastNavmeshBuildBounds`,
/// `navmeshRebuildPending`.
#[derive(Resource, Default)]
pub struct Settles(HashMap<Entity, Settle>);

impl Settles {
    pub fn remove(&mut self, e: &Entity) {
        self.0.remove(e);
    }
}

/// port: BaseVehicle.ServerInit's navmesh fields
#[crate::probe::hit]
pub fn server_init(world: &mut DeferredWorld, e: Entity, bounds: Bounds) {
    let (Some(tf), now) = (world.get::<Transform>(e).copied(), time(world)) else { return };
    if let Some(mut s) = world.get_resource_mut::<Settles>() {
        s.0.insert(e, Settle { last_position: tf.position, moved_at: now, bounds, pending: false });
    }
}

/// The save's vehicles (their `ServerInit` ran before the prefab table loaded).
pub fn restored(world: &mut World) {
    let mut q = world.query_filtered::<Entity, With<crate::entity::Networkable>>();
    let all: Vec<Entity> = q.iter(world).collect();
    let mut dw = DeferredWorld::from(&mut *world);
    for e in all {
        if super::hooks::is_any(&dw, e, &["BaseVehicle"]) && let Some(b) = world_bounds(&dw, e) {
            server_init(&mut dw, e, b);
        }
    }
}

/// port: BaseVehicle.TransformChanged — every tracked vehicle, at the frame's end.
#[crate::probe::hit]
pub fn transform_changed(world: &mut World) {
    let Some(mut s) = world.remove_resource::<Settles>() else { return };
    let now = time(world);
    if world.resource::<crate::sim::SimTime>().frame == 40 {
        tracing::debug!(target: "rsf_server::navbuild", "navbuild settle: {} vehicles tracked", s.0.len());
    }
    let mut start = Vec::new();
    for (&e, v) in s.0.iter_mut() {
        let Some(p) = world.get::<Transform>(e).map(|t| t.position) else { continue };
        let (dx, dy, dz) = (p.x - v.last_position.x, p.y - v.last_position.y, p.z - v.last_position.z);
        if (dx * dx + dy * dy + dz * dz).sqrt() > 1.0 {
            v.last_position = p;
            v.moved_at = now;
            if !v.pending {
                v.pending = true;
                start.push(e);
            }
        }
    }
    world.insert_resource(s);
    start.sort_unstable_by_key(|e| world.get::<crate::entity::Networkable>(*e).map(|n| n.id.0));
    for e in start {
        tracing::debug!(target: "rsf_server::navbuild", "navbuild settle: {:?} moved at {now}", world.get::<crate::entity::Networkable>(e).map(|n| n.id.0));
        invoke_randomized(world, e, CHECK, 1.0, 0.25, 0.0);
    }
}

/// port: BaseVehicle.CheckNavmeshSettled
#[crate::probe::hit]
pub fn check_navmesh_settled(world: &mut World, e: Entity) {
    let now = time(world);
    let settled = world.get_resource::<Settles>().and_then(|s| s.0.get(&e)).is_some_and(|v| now - v.moved_at >= 1.0);
    if settled {
        cancel_invoke(world, e, CHECK);
        rebuild_tile(world, e);
    }
}

/// port: BaseVehicle.RebuildTile
#[crate::probe::hit]
fn rebuild_tile(world: &mut World, e: Entity) {
    let Some(new) = world_bounds(world, e) else { return };
    let Some(old) = world.get_resource_mut::<Settles>().and_then(|mut s| {
        let v = s.0.get_mut(&e)?;
        v.pending = false;
        Some(std::mem::replace(&mut v.bounds, new))
    }) else {
        return;
    };
    let mut dw = DeferredWorld::from(&mut *world);
    rebuild_tiles_in_bounds(&mut dw, old);
    rebuild_tiles_in_bounds(&mut dw, new);
    super::flush(world);
}
