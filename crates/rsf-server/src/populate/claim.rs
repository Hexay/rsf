//! A ported spawn in a replayed window takes the delayed pin that recorded vanilla's same spawn:
//! the pin's uid becomes the spawn's and the pin is dropped, so the two never both place it.

use bevy_ecs::prelude::*;

use super::pinned::Delayed;
use crate::math::Vec3;

/// How far a recorded spawn may lie from ours' (drop-to-ground rays, float noise).
const NEAR: f32 = 0.05;

/// The delayed pin of `uid` (a spawn that took vanilla's recorded uid, `id_pins`), taken off the queue.
pub fn claim_uid(world: &mut World, uid: u64) -> Option<crate::gather::pins::WorldPin> {
    let mut d = world.get_resource_mut::<Delayed>()?;
    let i = d.queue.iter().position(|p| p.uid == uid)?;
    Some(d.queue.remove(i))
}

/// The uid of the first delayed pin of `prefab` within [`NEAR`] of `pos`, taken off the queue;
/// `None` outside replays or when none recorded it.
pub fn claim(world: &mut World, prefab: u32, pos: Vec3) -> Option<u64> {
    let mut d = world.get_resource_mut::<Delayed>()?;
    let near = |p: &[f32; 3]| {
        let (x, y, z) = (p[0] - pos.x, p[1] - pos.y, p[2] - pos.z);
        x * x + y * y + z * z <= NEAR * NEAR
    };
    let i = d.queue.iter().rposition(|p| p.prefab == prefab && near(&p.pos))?;
    Some(d.queue.remove(i).uid)
}
