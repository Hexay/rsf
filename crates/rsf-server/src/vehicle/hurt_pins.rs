//! Vanilla's hurt-trigger enters (`rsf.pins` `hurt_enters`, tools/replay probe_hurt.rs): an unseen
//! heli's kill triggers. A grounded heli with no driver never sleeps (heli-kill repro r1: 33 s,
//! `Reserved7` never set): its wheels jitter `linearVelocity.y` across 0 every few 16 Hz steps, and
//! only its network subscribers get the poses. In a gap with none, ours replays the recorded
//! enters (`TriggerHurtNotChild.IsInterested` true) instead of the unseen jitter.

use bevy_ecs::prelude::*;
use serde::Deserialize;

use crate::entity::Transform;
use crate::entity::player::Player;
use crate::gather::pins::SpawnPins;

#[derive(Debug, Clone, Deserialize)]
pub struct HurtEnter {
    pub t: f64,
    pub userid: u64,
}

/// A pinned enter turns the triggers on for the physics step holding it (16 Hz).
const STEP: f64 = 0.0625;
/// A pinned player this far from a heli entered another trigger.
const NEAR: f32 = 12.0;

/// Whether a pinned enter of a player next to `heli` falls in the physics step at `now`.
pub fn due(world: &World, heli: Entity, now: f64) -> bool {
    let Some(pins) = world.get_resource::<SpawnPins>() else { return false };
    let Some(at) = world.get::<Transform>(heli).map(|t| rsf_physics::Vec3::from(t.position)) else { return false };
    let users: Vec<u64> = pins.vehicles.hurt_enters.iter().filter(|h| (h.t - now).abs() <= STEP / 2.0).map(|h| h.userid).collect();
    if users.is_empty() {
        return false;
    }
    let Some(mut q) = world.try_query::<(&Player, &Transform)>() else { return false };
    q.iter(world).any(|(p, tf)| users.contains(&p.userid) && (rsf_physics::Vec3::from(tf.position) - at).length() <= NEAR)
}
