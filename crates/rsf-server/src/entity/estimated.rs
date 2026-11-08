//! `BasePlayer.estimatedVelocity` / `estimatedSpeed`: the last finalized tick path's start→end
//! over its frame time (ServerFinalizePlayers), read by eye and projectile validation.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::tick_history::magnitude;

#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct EstimatedVelocity {
    pub velocity: PVec3,
    /// `estimatedSpeed` (below 0.01: 0).
    pub speed: f32,
}

/// port: BasePlayer.UpdateEstimatedVelocity
pub fn update(world: &mut World, e: Entity, last: PVec3, current: PVec3, dt: f32) {
    let d = current - last;
    let velocity = rsf_physics::v3(d.x / dt, d.y / dt, d.z / dt);
    let speed = magnitude(velocity);
    world.entity_mut(e).insert(EstimatedVelocity {
        velocity,
        speed: if speed < 0.01 { 0.0 } else { speed },
    });
}

/// `estimatedVelocity` (zero before the first finalize and after a respawn).
pub fn get(world: &World, e: Entity) -> EstimatedVelocity {
    world
        .get::<EstimatedVelocity>(e)
        .copied()
        .unwrap_or_default()
}
