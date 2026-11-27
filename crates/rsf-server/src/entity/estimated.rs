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

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "<estimatedVelocity>k__BackingField",
        read: |w, e| w.get::<super::player::Player>(e).map(|_| crate::probe::V::from(w.get::<EstimatedVelocity>(e).copied().unwrap_or_default().velocity)),
        set: Some(|w, e, v| {
            let velocity = <PVec3 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
            let speed = magnitude(velocity);
            w.entity_mut(e).insert(EstimatedVelocity { velocity, speed: if speed < 0.01 { 0.0 } else { speed } });
            Ok(())
        }),
    }
}

/// port: BasePlayer.UpdateEstimatedVelocity
#[crate::probe::port(this = e)]
pub fn update(world: &mut World, e: Entity, last_pos: PVec3, current_pos: PVec3, delta_time: f32) {
    let d = current_pos - last_pos;
    let dt = delta_time;
    let velocity = rsf_physics::v3(d.x / dt, d.y / dt, d.z / dt);
    let speed = magnitude(velocity);
    world.entity_mut(e).insert(EstimatedVelocity {
        velocity,
        speed: if speed < 0.01 { 0.0 } else { speed },
    });
}

/// The finalized tick's `TickDeltaTime`: ours, or a replay's pinned vanilla one for that path
/// (`metabolism::pins::velocity_dt`).
pub fn tick_dt(world: &World, e: Entity, (a, b): (PVec3, PVec3), ours: f32) -> f32 {
    crate::metabolism::pins::velocity_dt(world, e, [a.x, a.y, a.z], [b.x, b.y, b.z]).unwrap_or(ours)
}

/// `estimatedVelocity = Vector3.zero` (RespawnAt).
/// Absent already reads as zero; inserting would move the archetype (query order).
pub fn reset(world: &mut World, e: Entity) {
    if let Some(mut v) = world.get_mut::<EstimatedVelocity>(e) {
        *v = EstimatedVelocity::default();
    }
}

/// `estimatedSpeed2D`: `UpdateEstimatedVelocity`'s `estimatedVelocity.Magnitude2D()` (below 0.01: 0).
pub fn speed_2d(world: &World, e: Entity) -> f32 {
    let v = get(world, e).velocity;
    let s = (v.x * v.x + v.z * v.z).sqrt();
    if s < 0.01 { 0.0 } else { s }
}

/// `estimatedVelocity` (zero before the first finalize and after a respawn).
pub fn get(world: &World, e: Entity) -> EstimatedVelocity {
    world
        .get::<EstimatedVelocity>(e)
        .copied()
        .unwrap_or_default()
}
