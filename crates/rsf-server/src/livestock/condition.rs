//! port: LivestockAnimal.TickCondition on the needs queue (rsf-ai `Livestock::tick_condition`), with
//! `SaveCondition`/`LoadCondition` (`breedingPaused`). `conditionSecondsSpent`/`Skipped` are
//! `GetConditionDebugInfo`'s only: never saved or sent. The health write is live mode's only
//! ([`health_writes`]).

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
}

fn record(world: &World, e: Entity) -> Option<&rsf_proto::generated::protobuf::LivestockAnimal> {
    world.get::<Restored>(e)?.0.livestock_animal.as_deref()
}

/// `TickCondition(timeSince)` at the head of `TickNeeds`, before the needs decay; `needs` are the
/// queue's values before this job.
pub fn tick(world: &mut World, e: Entity, all: &mut HashMap<u64, Condition>, id: u64, needs: &Needs, dt: f32) {
    let rec = record(world, e);
    // LoadCondition; InitCondition keeps a loaded save's value.
    let st = all.entry(id).or_insert_with(|| Condition { breeding_paused: rec.is_some_and(|l| l.breeding_paused), ..Default::default() });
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
    o.tick_condition(&mut Env { world, e, night }, &Convars::default(), dt);
    *st = Condition {
        breeding_paused: o.breeding_paused,
        unsent_health: o.life.condition_unsent_health,
        seconds_spent: o.life.condition_seconds_spent,
        seconds_skipped: o.life.condition_seconds_skipped,
    };
}

fn state(world: &World, e: Entity) -> Option<&Condition> {
    let id = world.get::<Networkable>(e)?.id.0;
    world.get_resource::<SpawnPins>()?.clocks.conditions.get(&id)
}

/// `conditionUnsentHealth` (0 before the first tick).
pub fn unsent_health(world: &World, e: Entity) -> f32 {
    state(world, e).map_or(0.0, |c| c.unsent_health)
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

/// Whether `SetHealth`/`DieOfNeglect` reach the world.
// TODO(exact): only under rsf.livestock.live until the window start's conditionUnsentHealth is an input (never saved; tap pending)
fn health_writes(world: &World) -> bool {
    world.get_resource::<crate::config::ServerConfig>().is_some_and(|c| c.ai.livestock_live)
}

impl ConditionEnv for Env<'_> {
    fn max_health(&mut self) -> f32 {
        health_port::max_health(self.world, self.e)
    }
    fn health(&mut self) -> f32 {
        health_port::get_health(self.world, self.e)
    }
    fn set_health(&mut self, v: f32) {
        if health_writes(self.world) {
            health_port::set_health_and_send(self.world, self.e, v);
        }
    }
    fn die(&mut self, hunger: Option<f32>) {
        if !health_writes(self.world) {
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
