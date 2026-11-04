//! What a replayed recording fixes about players' lives (rsf.pins, `gather::pins::SpawnPins`):
//! each `RespawnAt`'s `StartHealth` roll, and a wound that happened before a window's save
//! (`lastWoundedStartTime` is not saved) — docs/net/REPLAY.md § Several sessions.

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
    /// Per userid, the pins'-clock seconds of its last `ApplyWoundedStartTime` before the
    /// recording: vanilla killed it outright within `server.rewounddelay` of that.
    #[serde(default)]
    wounded_before: HashMap<String, f64>,
    /// Per userid, the pins'-clock end of a hostility window marked before the recording
    /// (`State.unHostileTimestamp` lives in PlayerState, not the save).
    #[serde(default)]
    hostile_before: HashMap<String, f64>,
    /// The recording's NPC hits on players, in time order (`combat::npc_hits`).
    #[serde(default)]
    npc_hits: VecDeque<super::npc_hits::NpcHit>,
    /// The window save's fireballs: when each thought and went out (`weapons::fire_pins`).
    #[serde(default)]
    pub saved_fireballs: Vec<crate::weapons::fire_pins::SavedFire>,
    /// Fireballs the recording's fireballs spread, in time order (`weapons::fire_pins`).
    #[serde(default)]
    pub fireball_spreads: VecDeque<crate::weapons::fire_pins::FireSpread>,
}

impl CombatPins {
    /// The NPC hits due by pins'-clock `now`, consumed.
    pub fn take_npc_hits(&mut self, now: f64) -> Vec<super::npc_hits::NpcHit> {
        let n = self.npc_hits.iter().take_while(|h| h.t <= now).count();
        self.npc_hits.drain(..n).collect()
    }
}

fn pins(world: &mut World) -> Option<Mut<'_, CombatPins>> {
    world.get_resource_mut::<SpawnPins>().map(|p| p.map_unchanged(|p| &mut p.combat))
}

/// The pinned health of `userid`'s next `RespawnAt`, consumed.
pub fn take_start_health(world: &mut World, userid: u64) -> Option<f32> {
    pins(world)?.start_health.get_mut(&userid.to_string())?.pop_front().flatten()
}

/// The pinned wound start of `userid` before the recording, on the sim clock.
pub fn wounded_before(world: &World, userid: u64) -> Option<f32> {
    let at = *world.get_resource::<SpawnPins>()?.combat.wounded_before.get(&userid.to_string())?;
    let clock = crate::populate::pinned::clock(world).unwrap_or(0.0);
    Some(world.resource::<crate::sim::SimTime>().seconds() - (clock - at) as f32)
}

/// The pinned pre-recording `unHostileTimestamp` of `userid`, on the sim clock.
pub fn hostile_before(world: &World, userid: u64) -> Option<f32> {
    let until = *world.get_resource::<SpawnPins>()?.combat.hostile_before.get(&userid.to_string())?;
    let clock = crate::populate::pinned::clock(world).unwrap_or(0.0);
    Some(world.resource::<crate::sim::SimTime>().seconds() - (clock - until) as f32)
}

/// `ResetWoundingVars` of `userid`: the pre-recording wound no longer counts.
pub fn forget_wound(world: &mut World, userid: u64) {
    if let Some(mut p) = pins(world) {
        p.wounded_before.remove(&userid.to_string());
    }
}
