//! Unity's interpolated Rigidbody: before a frame's fixed steps it writes each interpolated body's
//! PhysX pose back to its transform, so a transform move no transform sync has pushed to PhysX
//! yet is lost. While `autoSyncTransforms` is on, every physics query syncs. A body
//! `CreateEntity` made at the origin and moved before `Spawn` (`FireBall.TryToSpread`) keeps its
//! spot only when a query or a frame's [`server_cycle`] runs before the next fixed step; otherwise it
//! starts that step from the origin, falls through the world and dies by `OnInvalidPosition`.
//! Probed with tools/tap `FireBallTap` (docs/server/HELI.md § Physics, wreck fireballs).

use bevy_ecs::prelude::*;

use super::{FIXED_DT, PhysicsClock};
use crate::entity::Transform;
use crate::physics::Physics;
use crate::sim::SimTime;

struct Pending {
    e: Entity,
    /// `PhysicsWorld::query_count` at its move, shifted past the excluded queries.
    seen: u64,
    /// Moved by an invoke in the current frame (only those skip the Update-phase window).
    this_frame: bool,
}

#[derive(Resource, Default)]
pub struct PendingSync {
    bodies: Vec<Pending>,
    paused: Option<u64>,
}

fn count(world: &World) -> u64 {
    world.resource::<Physics>().world.query_count()
}

/// `e` was moved off the origin it was created at; no sync has run since. `in_invoke`: by an
/// invoke (LateUpdate), not an RPC (Update: the paused window's queries come after it).
pub fn moved_from_origin(world: &mut World, e: Entity, in_invoke: bool) {
    let seen = count(world);
    tracing::debug!("pose_sync: {e:?} moved at {}", world.resource::<SimTime>().seconds());
    world.get_resource_or_init::<PendingSync>().bodies.push(Pending { e, seen, this_frame: in_invoke });
}

/// After ours runs the invokes that move such bodies: the systems up to [`resume`] are Update-phase
/// work that vanilla runs before `InvokeHandler.LateUpdate`, so their queries come before the move.
pub fn pause(world: &mut World) {
    if world.get_resource::<PendingSync>().is_some_and(|p| !p.bodies.is_empty()) {
        let now = count(world);
        world.resource_mut::<PendingSync>().paused = Some(now);
    }
}

/// `InvokeHandler.LateUpdate`'s slot: queries count again.
pub fn resume(world: &mut World) {
    let now = count(world);
    let Some(mut p) = world.get_resource_mut::<PendingSync>() else { return };
    let Some(at) = p.paused.take() else { return };
    for b in p.bodies.iter_mut().filter(|b| b.this_frame) {
        b.seen += now - at;
    }
}

/// `ServerMgr.Update`'s `Physics.SyncTransforms` before `BasePlayer.ServerCycle` (`physics.batchsynctransforms`, on by
/// default): every move so far is synced, whether or not anything queried.
pub fn server_cycle(world: &mut World) {
    if let Some(mut p) = world.get_resource_mut::<PendingSync>() {
        p.bodies.clear();
    }
}

/// Frame start (vanilla's FixedUpdate comes first): a body no query synced is put back at the
/// origin when this frame runs a fixed step.
pub fn frame_start(world: &mut World) {
    let Some(mut bodies) = world.get_resource_mut::<PendingSync>().map(|mut p| std::mem::take(&mut p.bodies)) else { return };
    if bodies.is_empty() {
        return;
    }
    let now = count(world);
    let steps = world.get_resource_or_init::<PhysicsClock>().0 + FIXED_DT <= crate::determinism::start::time(world);
    bodies.retain(|b| now == b.seen && world.get_entity(b.e).is_ok());
    if steps {
        for b in bodies.drain(..) {
            tracing::debug!("pose_sync: {:?} back at the origin at {}", b.e, world.resource::<SimTime>().seconds());
            if let Some(mut tf) = world.get_mut::<Transform>(b.e) {
                tf.position = crate::math::Vec3::ZERO;
            }
            crate::entity::colliders::move_colliders(world, b.e);
        }
    }
    for b in &mut bodies {
        b.this_frame = false;
    }
    world.resource_mut::<PendingSync>().bodies = bodies;
}
