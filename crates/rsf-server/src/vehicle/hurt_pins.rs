//! Vanilla's hurt-trigger enters (`rsf.pins` `hurt_enters`, tools/replay probe_hurt.rs) drive a
//! heli's kill triggers in a window that probed them. A grounded heli with no driver never sleeps
//! (heli-kill repro r1: 33 s, `Reserved7` never set): its wheels jitter `linearVelocity.y` across 0
//! every few 16 Hz steps, unseen between poses and not exact on them (the velocity sign is read off
//! recorded poses; social2-poi-s38 kills 32.84 / 36.38). So the recorded enters
//! (`TriggerHurtNotChild.IsInterested` true) stand for the jitter whenever present.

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

/// An NPC's enter into an empty hurt trigger (tools/replay `probe_hurt::npc_enters`). Its brain is
/// not ported: a puppet pushed out by `TriggerPlayerForce` walks back in vanilla, every ~0.31 s
/// (clans-results-s33 boar 29124: 331 enters, none ticked past `DamageDelay`), while ours holds
/// its last pose through a track gap (19 s there: no viewer) and stays inside.
#[derive(Debug, Clone, Deserialize)]
pub struct NpcEnter {
    pub t: f64,
    pub ent: u64,
}

/// The NPCs (net ids) vanilla entered into a hurt trigger in the physics step at pins-clock `now`:
/// one ours holds from earlier left and re-entered.
pub fn npc_enters(world: &World, now: f64) -> Vec<u64> {
    let Some(pins) = world.get_resource::<SpawnPins>() else { return Vec::new() };
    pins.vehicles.hurt_npc_enters.iter().filter(|h| (h.t - now).abs() <= STEP / 2.0).map(|h| h.ent).collect()
}

/// Whether a speed-toggled trigger (`hurt_volume::speed_gated`) may take a new non-player in the
/// step at pins-clock `now`: only where vanilla entered one into some trigger; true without the
/// probe. Why: docs/server/VEHICLES.md § TriggerHurtNotChild (front/rear triggers).
pub fn npc_may_enter(world: &World, now: f64) -> bool {
    let Some(times) = world.get_resource::<SpawnPins>().and_then(|p| p.vehicles.hurt_npc_enter_times.as_ref()) else { return true };
    times.iter().any(|t| (t - now).abs() <= STEP / 2.0)
}

/// Whether a speed-toggled trigger may take player `userid` in the step at pins-clock `now`: only
/// where vanilla's `IsInterested` took that player within the step (an enter's first `OnTick` runs
/// in its frame), or its probe was capped; true without the probe. Why: docs/server/VEHICLES.md
/// § TriggerHurtNotChild (front/rear triggers).
pub fn player_may_enter(world: &World, now: f64, userid: u64) -> bool {
    let Some(pins) = world.get_resource::<SpawnPins>() else { return true };
    let Some(enters) = pins.vehicles.hurt_enters.as_ref() else { return true };
    pins.vehicles.hurt_capped.iter().any(|&[a, b]| a - STEP / 2.0 <= now && now <= b)
        || enters.iter().any(|h| h.userid == userid && (h.t - now).abs() <= STEP / 2.0)
}

/// A pinned enter turns the triggers on for the physics step holding it (16 Hz).
const STEP: f64 = 0.0625;
/// A pinned player this far from a heli entered another trigger.
const NEAR: f32 = 12.0;

/// Whether `heli`'s kill triggers are on in the physics step at pins-clock `now`: a pinned enter of
/// a player next to it falls in the step. None: the window has no enter probe.
pub fn due(world: &World, heli: Entity, now: f64) -> Option<bool> {
    let enters = world.get_resource::<SpawnPins>()?.vehicles.hurt_enters.as_ref()?;
    let users: Vec<u64> = enters.iter().filter(|h| (h.t - now).abs() <= STEP / 2.0).map(|h| h.userid).collect();
    if users.is_empty() {
        return Some(false);
    }
    let Some(at) = world.get::<Transform>(heli).map(|t| rsf_physics::Vec3::from(t.position)) else { return Some(false) };
    let Some(mut q) = world.try_query::<(&Player, &Transform)>() else { return Some(false) };
    Some(q.iter(world).any(|(p, tf)| users.contains(&p.userid) && (rsf_physics::Vec3::from(tf.position) - at).length() <= NEAR))
}
