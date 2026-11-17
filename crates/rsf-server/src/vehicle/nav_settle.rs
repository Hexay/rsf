//! A vehicle's navmesh settle rebuilds: `BaseVehicle.TransformChanged` notes each move over 1 m
//! and starts `CheckNavmeshSettled` (`InvokeRepeating(1, 0.25)`), which once the vehicle stayed
//! put for 1 s rebuilds the tiles under its old and new bounds. Only while ours builds navmesh
//! tiles (`npc::navbuild`); the invoke runs on lockstep's `InvokeHandler`.

use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use rsf_nav::build::params::Bounds;

use crate::entity::Transform;
use crate::entity::invoke_handler::{cancel_invoke, invoke_randomized, is_invoking};
use crate::entity::net_cached::with_query;
use crate::math::Vec3;
use crate::npc::navbuild::hooks::world_bounds;
use crate::npc::navbuild::queue::{NavRequests, rebuild_tiles_in_bounds};

pub const CHECK: &str = "BaseVehicle.CheckNavmeshSettled";

#[derive(Component, Debug, Clone, Copy)]
pub struct NavSettle {
    last_pos: Vec3,
    last_move: f32,
    pending: bool,
    bounds: Bounds,
}

/// port: BaseVehicle.ServerInit — `lastNavmeshBuildBounds`, `lastPosition`, `lastNavmeshMoveTime`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !world.contains_resource::<NavRequests>() {
        return;
    }
    let (Some(tf), Some(bounds)) = (world.get::<Transform>(e), world_bounds(world, e)) else { return };
    let last_pos = tf.position;
    let last_move = crate::determinism::start::time(world);
    world.entity_mut(e).insert(NavSettle { last_pos, last_move, pending: false, bounds });
}

/// Per frame, after the moves: each vehicle's `TransformChanged` (its fixed-time position tick).
pub fn frame(world: &mut World) {
    if !world.contains_resource::<NavRequests>() {
        return;
    }
    // Gotcha: a restored vehicle's ServerInit runs before the tile builder exists.
    let late: Vec<Entity> = with_query::<Entity, (With<super::Vehicle>, Without<NavSettle>), _>(world, |q, world| q.iter(world).collect());
    for e in late {
        server_init(world, e);
    }
    let moved: Vec<(Entity, Vec3)> = with_query::<(Entity, &Transform, &NavSettle), (), _>(world, |q, world| {
        q.iter(world).filter(|(_, tf, s)| distance(tf.position, s.last_pos) > 1.0).map(|(e, tf, _)| (e, tf.position)).collect()
    });
    for (e, pos) in moved {
        transform_changed(world, e, pos);
    }
}

/// `Vector3.Distance`.
fn distance(a: Vec3, b: Vec3) -> f32 {
    crate::math::unity::magnitude(rsf_physics::v3(a.x - b.x, a.y - b.y, a.z - b.z))
}

/// port: BaseVehicle.TransformChanged — the navmesh part (moved over 1 m).
#[crate::probe::hit]
fn transform_changed(world: &mut World, e: Entity, pos: Vec3) {
    let now = crate::determinism::start::time(world);
    let Some(mut s) = world.get_mut::<NavSettle>(e) else { return };
    s.last_pos = pos;
    s.last_move = now;
    if !s.pending {
        s.pending = true;
        invoke_randomized(world, e, CHECK, 1.0, 0.25, 0.0);
    }
}

/// port: BaseVehicle.CheckNavmeshSettled
#[crate::probe::hit]
pub fn check_navmesh_settled(world: &mut World, e: Entity) {
    let now = crate::determinism::start::time(world);
    let Some(s) = world.get::<NavSettle>(e).copied() else { return };
    if now - s.last_move < 1.0 {
        return;
    }
    if is_invoking(world, e, CHECK) {
        cancel_invoke(world, e, CHECK);
    }
    rebuild_tile(world, e, s);
}

/// port: BaseVehicle.RebuildTile — the old bounds, then the new.
#[crate::probe::hit]
fn rebuild_tile(world: &mut World, e: Entity, s: NavSettle) {
    let bounds = world_bounds(world, e).unwrap_or(s.bounds);
    if let Some(mut n) = world.get_mut::<NavSettle>(e) {
        n.pending = false;
        n.bounds = bounds;
    }
    let mut dw = DeferredWorld::from(&mut *world);
    rebuild_tiles_in_bounds(&mut dw, s.bounds);
    rebuild_tiles_in_bounds(&mut dw, bounds);
}
