//! A physics step's pinned poses, before the frame's messages: vanilla steps its rigidbodies in FixedUpdate, so an RPC
//! of that frame (a seat change's dismount point, netids-spawnpins-s15 23.642 s) already sees them. Their sends stay
//! where vanilla's are, after the messages (`track::frame`).

use bevy_ecs::prelude::*;

use super::track::{GunTicks, STEP_STAMP_LAG, StepPin, Track, place};
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;

/// Moves each tracked body to the pose this frame's physics step gave it. A gun's is `track::frame`'s.
pub fn before_messages(world: &mut World) {
    if !super::hurt::physics_stepped(world) {
        return;
    }
    let Some(t) = crate::populate::pinned::clock(world) else { return };
    let mut due: Vec<(u64, Entity, StepPin)> = with_query::<(Entity, &Networkable, &Track), Without<GunTicks>, _>(world, |q, world| {
        q.iter(world).filter_map(|(e, n, tr)| Some((n.id.0, e, tr.last_due(t + STEP_STAMP_LAG)?))).collect()
    });
    due.sort_unstable_by_key(|d| d.0);
    for (_, e, s) in due {
        if !simulated(world, e) {
            place(world, e, &s);
        }
    }
}

/// Whether PhysX moves the body itself: its pins only log.
#[cfg(feature = "physx")]
fn simulated(world: &World, e: Entity) -> bool {
    use crate::item_physics::physx;
    physx::cars::start(world, e).is_some() || physx::boat::holds(world, e) || physx::holds_ride(world, e)
}

#[cfg(not(feature = "physx"))]
fn simulated(_: &World, _: Entity) -> bool {
    false
}
