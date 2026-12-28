//! A physics step's pinned poses, in vanilla's order of a frame: its FixedUpdates (still at the pose of the step
//! before: a boat's `IsFlipped` dismount, clocks5-hunt-s1-tt #215), the physics step, then its RPCs, at the new pose (a
//! seat change's dismount point, netids-spawnpins-s15 23.642 s). Outside lockstep ours runs the FixedUpdates after the
//! messages, so the old pose comes back for them. The poses' sends stay after the messages, as vanilla's
//! (`track::frame`).

use bevy_ecs::prelude::*;

use super::track::{GunTicks, STEP_STAMP_LAG, Track, place, pose_of};
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;
use crate::math::Vec3;

type Pose = (Vec3, Vec3);

/// Moves each tracked body to the pose this frame's physics step gave it. A gun's is `track::frame`'s.
pub fn before_messages(world: &mut World) {
    if !super::hurt::physics_stepped(world) {
        return;
    }
    let Some(t) = crate::populate::pinned::clock(world) else { return };
    let due = poses(world, |tr| tr.last_due(t + STEP_STAMP_LAG).map(|s| s.pose()));
    for (e, new) in due {
        if !simulated(world, e) {
            exchange(world, e, new);
        }
    }
}

/// Each body [`before_messages`] moved goes back to where the frame's FixedUpdates find it.
pub fn before_fixed(world: &mut World) {
    for (e, old) in poses(world, |tr| tr.6) {
        exchange(world, e, old);
    }
}

/// And on to the step's pose again.
pub fn after_fixed(world: &mut World) {
    for (e, new) in poses(world, |tr| tr.6) {
        place(world, e, new);
        if let Some(mut tr) = world.get_mut::<Track>(e) {
            tr.6 = None;
        }
    }
}

/// Moves the body to `to`; its track keeps the pose it had.
fn exchange(world: &mut World, e: Entity, to: Pose) {
    let was = pose_of(world, e);
    place(world, e, to);
    if let Some(mut tr) = world.get_mut::<Track>(e) {
        tr.6 = was;
    }
}

/// The tracked bodies `pick` has a pose for, in net id order.
fn poses(world: &mut World, pick: impl Fn(&Track) -> Option<Pose>) -> Vec<(Entity, Pose)> {
    let mut found: Vec<(u64, Entity, Pose)> = with_query::<(Entity, &Networkable, &Track), Without<GunTicks>, _>(world, |q, world| {
        q.iter(world).filter_map(|(e, n, tr)| Some((n.id.0, e, pick(tr)?))).collect()
    });
    found.sort_unstable_by_key(|d| d.0);
    found.into_iter().map(|(_, e, p)| (e, p)).collect()
}

/// Whether PhysX moves the body itself: its pins only log.
#[cfg(feature = "physx")]
fn simulated(world: &World, e: Entity) -> bool {
    use crate::item_physics::physx;
    physx::cars::start(world, e).is_some() || physx::boat::holds(world, e) || physx::holds_ride(world, e) || physx::parachute::holds(world, e)
}

#[cfg(not(feature = "physx"))]
fn simulated(_: &World, _: Entity) -> bool {
    false
}
