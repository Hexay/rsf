//! port: Rust.Ai.Gen2.LivestockAnimal.TickCondition on the needs queue (rsf-ai `Livestock::tick_condition`), with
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
    /// The window start's `conditionUnsentHealth` is known ([`Start`]) or live mode drives the herd.
    pub health_writes: bool,
}

/// `conditionUnsentHealth` at an animal's first job.
#[derive(Debug, Clone, Copy)]
pub enum Start {
    /// The capture's pin (`conditionUnsentHealth` bits, `DecayStarted`), if it has one.
    Pinned(Option<(u32, bool)>),
    /// Ours' own queue has run since `ServerInit`: 0.
    Known,
}

impl Condition {
    /// `LoadCondition` (InitCondition keeps a loaded save's value), plus the start pin `start`
    /// (`conditionUnsentHealth` bits, `DecayStarted`).
    fn loaded(world: &World, e: Entity, id: u64, start: Start) -> Self {
        let rec = record(world, e);
        let known = matches!(start, Start::Known);
        let start = if let Start::Pinned(pin) = start { pin } else { None };
        let live = known || world.get_resource::<crate::config::ServerConfig>().is_some_and(|c| c.ai.livestock_live);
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
pub fn tick(world: &mut World, e: Entity, all: &mut HashMap<u64, Condition>, start: Start, id: u64, needs: &Needs, dt: f32) {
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

/// A vector's recorded field on `e`'s condition state, as loaded until the first one set; the health is
/// then known, so a tick writes it.
fn set(world: &mut World, e: Entity, f: impl FnOnce(&mut Condition)) -> Result<(), String> {
    let id = world.get::<Networkable>(e).ok_or("no Networkable")?.id.0;
    let loaded = Condition { health_writes: true, ..Condition::loaded(world, e, id, Start::Known) };
    f(world.get_resource_mut::<SpawnPins>().ok_or("no SpawnPins")?.clocks.conditions.entry(id).or_insert(loaded));
    Ok(())
}

fn float(v: &serde_json::Value) -> Result<f32, String> {
    rsf_vectors::format::f32_of(v).ok_or_else(|| "not a float".to_owned())
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "conditionUnsentHealth",
        read: |w, e| super::lifecycle::is_livestock(w, e).then(|| crate::probe::V::F32(unsent_health(w, e))),
        set: Some(|w, e, v| float(v).and_then(|v| set(w, e, |c| c.unsent_health = v))),
    }
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "conditionSecondsSpent",
        read: |w, e| state(w, e).map(|c| crate::probe::V::F32(c.seconds_spent)),
        set: Some(|w, e, v| float(v).and_then(|v| set(w, e, |c| c.seconds_spent = v))),
    }
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "conditionSecondsSkipped",
        read: |w, e| state(w, e).map(|c| crate::probe::V::F32(c.seconds_skipped)),
        set: Some(|w, e, v| float(v).and_then(|v| set(w, e, |c| c.seconds_skipped = v))),
    }
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "breedingPaused",
        read: |w, e| state(w, e).map(|c| crate::probe::V::Bool(c.breeding_paused)),
        set: Some(|w, e, v| v.as_bool().ok_or_else(|| "not a bool".to_owned()).and_then(|v| set(w, e, |c| c.breeding_paused = v))),
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.SaveCondition — once a tick ran (before that the loaded value stands).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let (Some(c), Some(l)) = (state(world, e), msg.livestock_animal.as_deref_mut()) {
        l.breeding_paused = c.breeding_paused;
    }
}
