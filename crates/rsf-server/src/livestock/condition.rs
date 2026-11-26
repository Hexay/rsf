//! port: LivestockAnimal.TickCondition on the needs queue (rsf-ai `Livestock::tick_condition`), with
//! `SaveCondition`/`LoadCondition` (`breedingPaused`). `conditionSecondsSpent`/`Skipped` are
//! `GetConditionDebugInfo`'s only: never saved or sent. `conditionUnsentHealth` is never saved
//! either: a capture's start-mark pin (`ClockPins.livestock_cond`, tools/tap LivestockTap) seeds it,
//! and only then does `SetHealth`/`DieOfNeglect` reach the world by default ([`Condition::health_writes`]).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_ai::livestock::{Convars, Livestock};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::world_env::WorldEnv;
use crate::clocks::pins::Needs;
use crate::entity::Networkable;
use crate::entity::saved::Restored;
use crate::gather::pins::SpawnPins;

/// One animal's `TickCondition` fields.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Condition {
    pub breeding_paused: bool,
    pub unsent_health: f32,
    pub seconds_spent: f32,
    pub seconds_skipped: f32,
    /// The window start's `conditionUnsentHealth` is known (pinned) or live mode drives the herd.
    pub health_writes: bool,
}

impl Condition {
    /// `LoadCondition` (InitCondition keeps a loaded save's value), plus the start pin `start`
    /// (`conditionUnsentHealth` bits, `DecayStarted`).
    fn loaded(world: &World, e: Entity, id: u64, start: Option<(u32, bool)>) -> Self {
        let rec = record(world, e);
        let live = world.get_resource::<crate::config::ServerConfig>().is_some_and(|c| c.ai.livestock_live);
        match start {
            Some((_, decay)) if decay != rec.is_some_and(|l| l.decay_started) => {
                tracing::debug!(target: "rsf_server::validate", "livestock {id}: DecayStarted pinned {decay}, the record's differs");
            }
            None if !live => tracing::debug!(target: "rsf_server::validate", "livestock {id}: no livestock_cond at the window start; TickCondition's health write stays pinned"),
            _ => {}
        }
        Self {
            breeding_paused: rec.is_some_and(|l| l.breeding_paused),
            unsent_health: start.map_or(0.0, |(bits, _)| f32::from_bits(bits)),
            health_writes: live || start.is_some(),
            ..Default::default()
        }
    }
}

fn record(world: &World, e: Entity) -> Option<&rsf_proto::generated::protobuf::LivestockAnimal> {
    world.get::<Restored>(e)?.0.livestock_animal.as_deref()
}

/// `TickCondition(timeSince)` at the head of `TickNeeds`, before the needs decay; `needs` are the
/// queue's values before this job.
pub fn tick(world: &mut World, e: Entity, all: &mut HashMap<u64, Condition>, start: Option<(u32, bool)>, id: u64, needs: &Needs, dt: f32) {
    let st = all.entry(id).or_insert_with(|| Condition::loaded(world, e, id, start));
    let rec = record(world, e);
    let mut o = Livestock {
        genes: super::sync::of(world, e).genes,
        needs: needs.iter().map(|n| n.0).collect(),
        // TODO(exact): RefreshHusbandryClocks / OnAgeTimerStarted set it at runtime; ours keeps the loaded value
        decay_started: rec.is_some_and(|l| l.decay_started),
        breeding_paused: st.breeding_paused,
        ..Livestock::default()
    };
    o.life.condition_unsent_health = st.unsent_health;
    o.life.condition_seconds_spent = st.seconds_spent;
    o.life.condition_seconds_skipped = st.seconds_skipped;
    let night = crate::metabolism::sun::is_night(world);
    let writes = st.health_writes;
    o.tick_condition(&mut WorldEnv { world, e, night, writes, pre_spawn: false, out: Default::default() }, &Convars::default(), dt);
    *st = Condition {
        breeding_paused: o.breeding_paused,
        unsent_health: o.life.condition_unsent_health,
        seconds_spent: o.life.condition_seconds_spent,
        seconds_skipped: o.life.condition_seconds_skipped,
        health_writes: writes,
    };
}

fn state(world: &World, e: Entity) -> Option<&Condition> {
    let id = world.get::<Networkable>(e)?.id.0;
    crate::entity::id_pins::vanilla_rows(world, id).then_some(())?;
    world.get_resource::<SpawnPins>()?.clocks.conditions.get(&id)
}

/// `conditionUnsentHealth` (before the first tick: the start pin's, else 0).
pub fn unsent_health(world: &World, e: Entity) -> f32 {
    if let Some(c) = state(world, e) {
        return c.unsent_health;
    }
    let id = world.get::<Networkable>(e).map(|n| n.id.0).filter(|&id| crate::entity::id_pins::vanilla_rows(world, id));
    let pin = id.and_then(|id| world.get_resource::<SpawnPins>()?.clocks.livestock_cond.get(&id).copied());
    pin.map_or(0.0, |(bits, _)| f32::from_bits(bits))
}

/// `e`'s condition state as loaded (a first tick's), with `conditionUnsentHealth = h`. Gotcha: it
/// replaces any state held for `e`'s net id, which a reused id (the vector bench) would carry over.
fn set_unsent_health(world: &mut World, e: Entity, h: f32) -> Result<(), String> {
    let id = world.get::<Networkable>(e).ok_or("no Networkable")?.id.0;
    let st = Condition { unsent_health: h, ..Condition::loaded(world, e, id, None) };
    world.get_resource_mut::<SpawnPins>().ok_or("no SpawnPins")?.clocks.conditions.insert(id, st);
    Ok(())
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "conditionUnsentHealth",
        read: |w, e| super::lifecycle::is_livestock(w, e).then(|| crate::probe::V::F32(unsent_health(w, e))),
        set: Some(|w, e, v| set_unsent_health(w, e, rsf_vectors::format::f32_of(v).ok_or("not a float")?)),
    }
}

/// port: LivestockAnimal.SaveCondition — once a tick ran (before that the loaded value stands).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let (Some(c), Some(l)) = (state(world, e), msg.livestock_animal.as_deref_mut()) {
        l.breeding_paused = c.breeding_paused;
    }
}
