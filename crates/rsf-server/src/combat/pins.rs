//! What a replayed recording fixes about players' lives (rsf.pins, `gather::pins::SpawnPins`):
//! each `RespawnAt`'s `StartHealth` and metabolism rolls, and a wound that happened before a window's save
//! (`lastWoundedStartTime` is not saved) — docs/net/replay/SESSIONS.md § Several sessions.

use std::collections::{HashMap, VecDeque};

use bevy_ecs::prelude::*;
use serde::Deserialize;

use crate::gather::pins::SpawnPins;

/// Gotcha: string userid keys (the pins file is read through a `flatten`).
#[derive(Deserialize, Debug, Clone, Default)]
pub struct CombatPins {
    /// Per userid, each next `RespawnAt`'s health (null: not recorded).
    #[serde(default)]
    start_health: HashMap<String, VecDeque<Option<f32>>>,
    /// Per userid, each next `RespawnAt`'s `metabolism.Reset` rolls: `[calories, hydration]`.
    #[serde(default)]
    start_metabolism: HashMap<String, VecDeque<Option<[f32; 2]>>>,
    /// Per userid, the pins'-clock seconds of its last `ApplyWoundedStartTime` before the
    /// recording: vanilla killed it outright within `server.rewounddelay` of that.
    #[serde(default)]
    wounded_before: HashMap<String, f64>,
    /// Per userid, the pins'-clock time its wound held by the window's save ended (tools/replay
    /// wounds.rs `saved_wounds`).
    #[serde(default)]
    saved_wounds: HashMap<String, f64>,
    /// Per userid, the pins'-clock end of a hostility window marked before the recording
    /// (`State.unHostileTimestamp` lives in PlayerState, not the save).
    #[serde(default)]
    hostile_before: HashMap<String, f64>,
    /// The recording's NPC hits on players, in time order (`combat::npc_hits`).
    #[serde(default)]
    npc_hits: VecDeque<super::npc_hits::NpcHit>,
    /// The recording's NPC gunshots, in time order (`npc::shots`).
    #[serde(default)]
    npc_shots: VecDeque<crate::npc::shots::NpcShot>,
    /// The window save's fireballs: when each thought and went out (`weapons::fire_pins`).
    #[serde(default)]
    pub saved_fireballs: Vec<crate::weapons::fire_pins::SavedFire>,
    /// Fireballs the recording's fireballs spread, in time order (`weapons::fire_pins`).
    #[serde(default)]
    pub fireball_spreads: VecDeque<crate::weapons::fire_pins::FireSpread>,
    /// Per vanilla fireball uid, the pins'-clock `Think`s that found it off rest (`fire_pins::unrest`).
    #[serde(default)]
    pub fireball_unrest: HashMap<String, Vec<f64>>,
}

impl CombatPins {
    /// The NPC hits due by pins'-clock `now`, consumed.
    pub fn take_npc_hits(&mut self, now: f64) -> Vec<super::npc_hits::NpcHit> {
        let n = self.npc_hits.iter().take_while(|h| h.t <= now).count();
        self.npc_hits.drain(..n).collect()
    }

    /// The NPC shots due by pins'-clock `now`, consumed.
    pub fn take_npc_shots(&mut self, now: f64) -> Vec<crate::npc::shots::NpcShot> {
        let n = self.npc_shots.iter().take_while(|s| s.t <= now).count();
        self.npc_shots.drain(..n).collect()
    }
}

fn pins(world: &mut World) -> Option<Mut<'_, CombatPins>> {
    world.get_resource_mut::<SpawnPins>().map(|p| p.map_unchanged(|p| &mut p.combat))
}

/// The pinned health of `userid`'s next `RespawnAt`, consumed.
pub fn take_start_health(world: &mut World, userid: u64) -> Option<f32> {
    pins(world)?.start_health.get_mut(&userid.to_string())?.pop_front().flatten()
}

/// The pinned `[calories, hydration]` of `userid`'s next `RespawnAt`, consumed.
pub fn take_start_metabolism(world: &mut World, userid: u64) -> Option<[f32; 2]> {
    pins(world)?.start_metabolism.get_mut(&userid.to_string())?.pop_front().flatten()
}

/// The pinned wound start of `userid` before the recording, on `realtimeSinceStartup`.
pub fn wounded_before(world: &World, userid: u64) -> Option<f32> {
    let at = *world.get_resource::<SpawnPins>()?.combat.wounded_before.get(&userid.to_string())?;
    let clock = crate::populate::pinned::clock(world).unwrap_or(0.0);
    Some(crate::sim::real_time(world, crate::determinism::start::time(world) - (clock - at) as f32))
}

/// The pinned pre-recording `unHostileTimestamp` of `userid`, on the sim clock.
pub fn hostile_before(world: &World, userid: u64) -> Option<f32> {
    let until = *world.get_resource::<SpawnPins>()?.combat.hostile_before.get(&userid.to_string())?;
    let clock = crate::populate::pinned::clock(world).unwrap_or(0.0);
    Some(world.resource::<crate::sim::SimTime>().seconds() - (clock - until) as f32)
}

/// When the pins' clock starts (now): each saved wounded player's `WoundingTick` concludes at its
/// pinned end, the wound started before the window (rewound delay, immortality).
pub fn resume_saved_wounds(world: &mut World) {
    let Some(ends) = world.get_resource::<SpawnPins>().map(|p| p.combat.saved_wounds.clone()) else {
        return;
    };
    let now = world.resource::<crate::sim::SimTime>().seconds();
    let real = crate::sim::realtime(world);
    let mut q = world.query::<(Entity, &crate::entity::player::Player)>();
    let wounded: Vec<(Entity, u64)> = q
        .iter(world)
        .filter(|(_, p)| p.has(super::wounded::WOUNDED))
        .map(|(e, p)| (e, p.userid))
        .collect();
    for (e, userid) in wounded {
        let Some(&end) = ends.get(&userid.to_string()) else { continue };
        let end = end as f32;
        let started = (end - 1.0).min(0.0);
        let mut s = super::state::state(world, e);
        s.wounding.started = Some(real + started);
        s.wounding.duration = end - started - 0.5;
        s.wounding.next_tick = Some(now + end);
    }
}

/// `ResetWoundingVars` of `userid`: the pre-recording wound no longer counts.
pub fn forget_wound(world: &mut World, userid: u64) {
    if let Some(mut p) = pins(world) {
        p.wounded_before.remove(&userid.to_string());
    }
}
