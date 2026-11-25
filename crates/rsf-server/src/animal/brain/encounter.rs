//! `NPCEncounterTimer` on the server: rsf-ai `encounter::Encounter` on [`Parts`], ticked in
//! RunJob between the senses and the FSM (FSMComponent.cs:20-24). Its `onShouldGiveUp` listener
//! (BasicAnimalFsm.cs:103, Wolf2FSM.cs:111) triggers `EncounterEndTrans`; the allies' timers are
//! reached inline, as vanilla's `GetComponent<NPCEncounterTimer>()` calls.

use bevy_ecs::prelude::*;
use rsf_ai::agent::Agent;
use rsf_ai::encounter::{FIRE_RATE, MOUNTED_RATE};
use rsf_ai::hazards::HazardEnv;
use rsf_ai::sense::detect::Detect;
use rsf_ai::senses::Facts;
use rsf_ai::vision::SightWorld;

use super::hazards::{self, WorldHazards};
use super::sight::ServerSight;
use super::{Ai, Brain, Graph, Parts};
use crate::entity::{NetId, NetIndex, Networkable, Transform};

impl Brain {
    /// `onShouldGiveUp`'s listener: `EncounterEndTrans.Trigger()` (CritterAnimalFSM has none).
    fn encounter_end(&mut self, now: f64) {
        let Some(t) = self.handles.encounter_end else { return };
        match &mut self.fsm {
            Graph::Animal(f) => f.trigger(now, t, None),
            Graph::Predator(g) => g.fsm.trigger(now, t, None),
        }
    }
}

/// port: Rust.Ai.Gen2.NPCEncounterTimer.Tick (the host's part) — brain `e`'s timer with its
/// target's facts; on giving up its own `EncounterEndTrans` fires (`brain`), then each initial
/// ally's `GiveUp`.
#[crate::probe::hit]
pub(super) fn tick(world: &mut World, e: Entity, ai: &Ai, brain: &mut Brain, parts: &mut Parts, now: f64) {
    let facts = super::sight::target_facts(world, e, ai, &parts.senses);
    let has_target = super::host::find_target(parts, facts.as_ref(), now);
    let since = Some(crate::combat::hurt::seconds_since_attacked(world, e));
    let Parts { encounter, detect, agent, .. } = parts;
    let out = encounter.tick(now, has_target, since, || facts.as_ref().map_or(1.0, |f| rate(world, e, ai, detect, agent.as_ref(), f)));
    if out.restart_allies {
        for a in initial_allies(world, e, ai, parts) {
            with_ally(world, a, |_, p| p.encounter.start());
        }
    }
    if out.gave_up {
        brain.encounter_end(now);
        for a in initial_allies(world, e, ai, parts) {
            with_ally(world, a, |b, p| {
                if p.encounter.give_up() {
                    b.encounter_end(now);
                }
            });
        }
    }
}

/// The countdown's rate: 12 for a mounted non-NPC player target, 4 when
/// `Trans_TargetIsNearFire.Test(owner, senses)`, else 1.
fn rate(world: &World, e: Entity, ai: &Ai, detect: &mut Detect, agent: Option<&Agent>, target: &Facts) -> f32 {
    if target.non_npc_player() && super::host::mounted_of(world, Some(target)) {
        return MOUNTED_RATE;
    }
    if near_fire(world, e, ai, detect, agent, target) { FIRE_RATE } else { 1.0 }
}

/// `Trans_TargetIsNearFire.Test` (`onlySeeFireWhenClose` false) over the world; distances in `guards::near_fire`.
fn near_fire(world: &World, e: Entity, ai: &Ai, detect: &mut Detect, agent: Option<&Agent>, target: &Facts) -> bool {
    let Some(me) = world.get::<Networkable>(e).map(|n| n.id.0) else { return false };
    let spoken = || hazards::with_read(world, |m| m.noise.has_player_spoken_near(&mut WorldHazards(world), me, target.id, 16.0)).unwrap_or(false);
    if target.non_npc_player() && spoken() {
        return true;
    }
    let sight = ServerSight { me: Some(e), ..ServerSight::new(world, ai) };
    let Some(fire) = detect.find_fire(&mut super::detect::ServerDetect { sight, agent, nav: None }) else { return false };
    let owner = world.get::<Transform>(e).map_or(crate::math::Vec3::ZERO, |t| t.position);
    rsf_ai::fsm::guards::near_fire(target.position, WorldHazards(world).position(fire), [owner.x, owner.y, owner.z], false)
}

/// `Senses.GetInitialAllies` (dropping the invalid and dead).
fn initial_allies(world: &World, e: Entity, ai: &Ai, parts: &mut Parts) -> Vec<Entity> {
    let sw = ServerSight { me: Some(e), ..ServerSight::new(world, ai) };
    let mut out = Vec::new();
    let max_refresh = parts.sight.params.max_refresh;
    parts.sight.allies.initial(|id| sw.facts(id).is_some_and(|f| !f.dead), max_refresh, &mut out);
    out.into_iter().filter_map(|id| world.resource::<NetIndex>().0.get(&NetId(id)).copied()).collect()
}

/// `ally.GetComponent<NPCEncounterTimer>()`: `f` on its brain and parts (none: no timer).
fn with_ally(world: &mut World, ally: Entity, f: impl FnOnce(&mut Brain, &mut Parts)) {
    let Some(mut b) = world.get_mut::<Brain>(ally) else { return };
    let Some(mut parts) = b.parts.take() else { return };
    f(&mut b, parts.get_mut());
    b.parts = Some(parts);
}
