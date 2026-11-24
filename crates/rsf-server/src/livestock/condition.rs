//! port: LivestockAnimal.TickCondition on the needs queue (rsf-ai `Livestock::tick_condition`), with
//! `SaveCondition`/`LoadCondition` (`breedingPaused`). `conditionSecondsSpent`/`Skipped` are
//! `GetConditionDebugInfo`'s only: never saved or sent. `conditionUnsentHealth` is never saved
//! either: a capture's start-mark pin (`ClockPins.livestock_cond`, tools/tap LivestockTap) seeds it,
//! and only then does `SetHealth`/`DieOfNeglect` reach the world by default ([`Condition::health_writes`]).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_ai::livestock::{ConditionEnv, Convars, Livestock, LivestockEnv};
use rsf_ai::math::V3;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::clocks::pins::Needs;
use crate::gather::pins::SpawnPins;
use crate::combat::health_port;
use crate::combat::hit::HitInfo;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable, Transform};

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
    o.tick_condition(&mut Env { world, e, night, writes }, &Convars::default(), dt);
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
    world.get_resource::<SpawnPins>()?.clocks.conditions.get(&id)
}

/// `conditionUnsentHealth` (before the first tick: the start pin's, else 0).
pub fn unsent_health(world: &World, e: Entity) -> f32 {
    if let Some(c) = state(world, e) {
        return c.unsent_health;
    }
    let id = world.get::<Networkable>(e).map(|n| n.id.0);
    let pin = id.and_then(|id| world.get_resource::<SpawnPins>()?.clocks.livestock_cond.get(&id).copied());
    pin.map_or(0.0, |(bits, _)| f32::from_bits(bits))
}

/// port: LivestockAnimal.SaveCondition — once a tick ran (before that the loaded value stands).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let (Some(c), Some(l)) = (state(world, e), msg.livestock_animal.as_deref_mut()) {
        l.breeding_paused = c.breeding_paused;
    }
}

struct Env<'a> {
    world: &'a mut World,
    e: Entity,
    night: bool,
    /// [`Condition::health_writes`]; without it the health stays the pin's (untouched).
    writes: bool,
}

impl Env<'_> {
    fn of(&self, id: u64) -> Option<Entity> {
        self.world.get_resource::<NetIndex>()?.0.get(&NetId(id)).copied()
    }
    fn dead(&self, e: Option<Entity>) -> bool {
        e.and_then(|e| self.world.get::<crate::combat::hurt::Combat>(e)).is_some_and(|c| c.dead)
    }
}

impl LivestockEnv for Env<'_> {
    fn time(&self) -> f32 {
        self.world.resource::<crate::sim::SimTime>().seconds()
    }
    fn has_flag(&self, flag: u32) -> bool {
        crate::entity::state_port::has_flag(self.world, self.e, flag as i32)
    }
    fn set_flag_networked(&mut self, flag: u32, value: bool) {
        super::herd::set_networked_flag(self.world, self.e, flag as i32, value);
    }
    fn is_night(&self) -> bool {
        self.night
    }
    fn entity_exists(&mut self, id: u64) -> bool {
        self.of(id).is_some()
    }
    fn entity_position(&mut self, id: u64) -> Option<V3> {
        let p = self.world.get::<Transform>(self.of(id)?)?.position;
        Some([p.x, p.y, p.z])
    }
    fn is_destroyed(&mut self, id: u64) -> bool {
        self.of(id).is_none()
    }
    fn is_dead(&mut self, id: u64) -> bool {
        self.dead(self.of(id))
    }
    fn own_is_dead(&mut self) -> bool {
        self.dead(Some(self.e))
    }
    fn own_position(&mut self) -> V3 {
        let p = self.world.get::<Transform>(self.e).map(|t| t.position).unwrap_or_default();
        [p.x, p.y, p.z]
    }
    fn player_dead_sleeping_or_destroyed(&mut self, id: u64) -> bool {
        let Some(p) = self.of(id) else { return true };
        self.dead(Some(p)) || crate::entity::player_flags::is_sleeping(self.world, p)
    }
    fn own_id(&self) -> u64 {
        self.world.get::<Networkable>(self.e).map_or(0, |n| n.id.0)
    }
}

impl ConditionEnv for Env<'_> {
    fn max_health(&mut self) -> f32 {
        health_port::max_health(self.world, self.e)
    }
    fn health(&mut self) -> f32 {
        health_port::get_health(self.world, self.e)
    }
    fn set_health(&mut self, v: f32) {
        if self.writes {
            health_port::set_health_and_send(self.world, self.e, v);
        }
    }
    fn die(&mut self, hunger: Option<f32>) {
        if !self.writes {
            return;
        }
        let mut info = HitInfo { hit_entity: Some(self.e), ..Default::default() };
        if let Some(h) = hunger {
            info.damage_types.0[crate::combat::damage::HUNGER] += h;
        }
        if crate::combat::hurt::die(self.world, self.e) {
            crate::melee::on_died(self.world, self.e, &info);
        }
    }
}
