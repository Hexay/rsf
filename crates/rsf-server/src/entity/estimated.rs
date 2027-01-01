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
    /// `estimatedSpeed2D`: stored, as vanilla's auto-property is (a pre may hold any value).
    pub speed_2d: f32,
}

// pre keys apply in name order (Speed2D, Speed, Velocity): the velocity derives both speeds only
// when neither was recorded, i.e. it creates the component
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "<estimatedVelocity>k__BackingField",
        read: |w, e| w.get::<super::player::Player>(e).map(|_| crate::probe::V::from(stored(w, e).velocity)),
        set: Some(|w, e, v| {
            let velocity = <PVec3 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
            match w.get_mut::<EstimatedVelocity>(e) {
                Some(mut s) => s.velocity = velocity,
                None => {
                    let speed = magnitude(velocity);
                    let speed = if speed < 0.01 { 0.0 } else { speed };
                    w.entity_mut(e).insert(EstimatedVelocity { velocity, speed, speed_2d: speed_2d_of(velocity) });
                }
            }
            Ok(())
        }),
    }
}

macro_rules! speed_fields {
    ($($path:literal => $f:ident),*) => {$(
        crate::probe::inventory::submit! {
            crate::watch::Field {
                path: $path,
                read: |w, e| w.get::<super::player::Player>(e).map(|_| crate::probe::V::F32(stored(w, e).$f)),
                set: Some(|w, e, v| {
                    let x = rsf_vectors::format::f32_of(v).ok_or_else(|| format!("not a float: {v}"))?;
                    store(w, e, |s| s.$f = x);
                    Ok(())
                }),
            }
        }
    )*};
}

speed_fields!("<estimatedSpeed>k__BackingField" => speed, "<estimatedSpeed2D>k__BackingField" => speed_2d);

/// port: BasePlayer.UpdateEstimatedVelocity — the stores through the emitted setters.
#[crate::probe::port(this = e)]
pub fn update(world: &mut World, e: Entity, last_pos: PVec3, current_pos: PVec3, delta_time: f32) {
    use crate::emit::live::player as live;
    let d = current_pos - last_pos;
    let dt = delta_time;
    let velocity = rsf_physics::v3(d.x / dt, d.y / dt, d.z / dt);
    let speed = magnitude(velocity);
    live::set_estimated_velocity(world, e, velocity);
    live::set_estimated_speed(world, e, if speed < 0.01 { 0.0 } else { speed });
    live::set_estimated_speed_2d(world, e, speed_2d_of(velocity));
}

/// The stored fields (zero before the first finalize and after a respawn).
pub fn stored(world: &World, e: Entity) -> EstimatedVelocity {
    world.get::<EstimatedVelocity>(e).copied().unwrap_or_default()
}

/// port: BasePlayer.get_inferedVelocity — `inferedSpeed * estimatedVelocity.normalized`
#[crate::probe::hit]
pub fn infered_velocity(world: &World, e: Entity) -> [f32; 3] {
    use super::player_consts::model_flags::{DUCKED, SPRINTING};
    let s = stored(world, e);
    let flags = world.get::<super::player::Player>(e).map_or(0, |p| p.model_state.flags);
    let speed = match () {
        () if s.speed < 0.01 => 0.0,
        () if flags & SPRINTING != 0 => 5.5,
        () if flags & DUCKED != 0 => 1.7,
        () => 2.8,
    };
    rsf_unity::arr::normalized([s.velocity.x, s.velocity.y, s.velocity.z]).map(|v| speed * v)
}

/// One field store; the component's first insert is the first store.
pub fn store(world: &mut World, e: Entity, f: impl FnOnce(&mut EstimatedVelocity)) {
    match world.get_mut::<EstimatedVelocity>(e) {
        Some(mut s) => f(&mut s),
        None => {
            let mut s = EstimatedVelocity::default();
            f(&mut s);
            world.entity_mut(e).insert(s);
        }
    }
}

/// `estimatedVelocity.Magnitude2D()` (below 0.01: 0).
pub fn speed_2d_of(v: PVec3) -> f32 {
    let s = rsf_unity::unity::magnitude_xz(v);
    if s < 0.01 { 0.0 } else { s }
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

pub fn speed_2d(world: &World, e: Entity) -> f32 {
    crate::emit::live::player::estimated_speed_2d(world, e)
}

/// `estimatedVelocity` and `estimatedSpeed`, through their emitted getters.
pub fn get(world: &World, e: Entity) -> EstimatedVelocity {
    use crate::emit::live::player as live;
    EstimatedVelocity { velocity: live::estimated_velocity(world, e), speed: live::estimated_speed(world, e), speed_2d: live::estimated_speed_2d(world, e) }
}
