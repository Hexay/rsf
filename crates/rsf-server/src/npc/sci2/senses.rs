//! A scientist's `SenseComponent`: its tick before the FSM's, its eye, and what a hit tells it.

use bevy_ecs::prelude::*;
use rsf_ai::networking::Inputs;
use rsf_ai::scientist::target::Payload;
use rsf_ai::vision::sight::eye_transform;
use rsf_ai::vision::{Me, SightWorld};

use super::{Parts, Sci2Brain, backpack, pose};
use crate::animal::brain::detect::{self, ServerDetect};
use crate::animal::brain::sight::{Grids, ServerSight, me};
use crate::animal::brain::{Ai, Excl, npc_target};
use crate::combat::hit::HitInfo;
use crate::entity::Networkable;

/// The owner at its agent's pose.
pub(super) fn owner(world: &World, e: Entity, parts: &Parts, now: f64) -> Option<Me> {
    let at = parts.agent.as_ref().map(|a| (a.position, a.rotation)).or_else(|| pose(world, e))?;
    // GetEyeTransform looks along the body for an override and for a sprinting scientist alike
    let fixed = parts.agent.as_ref().is_some_and(|a| a.override_dir.is_some() || sprinting(a));
    Some(Me { override_direction: fixed, ..me(world, e, at, now)? })
}

/// port: Rust.Ai.Gen2.RustNavMeshAgent.get_IsSprinting
#[crate::probe::hit]
pub(super) fn sprinting(a: &rsf_ai::agent::Agent) -> bool {
    a.speed >= a.p.speeds[4]
}

/// `Senses.Tick()`, when its refresh interval has passed.
pub(super) fn tick(world: &mut World, e: Entity, ai: &Ai, grids: &Grids, parts: &mut Parts, now: f64) {
    if now < parts.sight.next_refresh {
        return;
    }
    let Some(me) = owner(world, e, parts, now) else { return };
    let near = grids.near(me.position, parts.sight.params.long_rect[2]);
    let asked: Vec<u64> = near.iter().copied().filter(|&id| id != me.id).chain(parts.senses.target).collect();
    npc_target::ask(world, ai, e, &parts.senses, asked, now);
    let world = &*world;
    let sight = || ServerSight { me: Some(e), ..ServerSight::new(world, ai) };
    let mut env = ServerDetect { sight: sight(), agent: parts.agent.as_ref(), nav: None };
    let detect = &mut parts.detect;
    parts.sight.tick_with(&mut parts.senses, &mut sight(), &me, &near, |s, senses| _ = detect::run(detect, s, senses, &mut env, &me, None));
}

/// `Senses.GetEyeTransform().rotation`.
pub(super) fn eye_rotation(world: &World, e: Entity, ai: &Ai, parts: &mut Parts, now: f64) -> Option<[f32; 4]> {
    let me = owner(world, e, parts, now)?;
    let sw = ServerSight { me: Some(e), ..ServerSight::new(world, ai) };
    let lkp = parts.sight.find_target_lkp(&mut parts.senses, &sw, true, false, false, now);
    parts.senses.agent_cached |= lkp.is_some();
    Some(eye_transform(me.center, me.position, me.rotation, lkp, me.override_direction, false).1)
}

/// What `NPCNetworking.Tick` reads, after the FSM tick.
pub(super) fn networking_inputs(world: &World, e: Entity, ai: &Ai, parts: &mut Parts, now: f64) -> Option<Inputs> {
    let eye_rotation = eye_rotation(world, e, ai, parts, now)?;
    let desired_swim_depth = parts.agent.as_ref()?.ext.desired_swim_depth;
    let sw = ServerSight { me: Some(e), ..ServerSight::new(world, ai) };
    let has_target = parts.sight.find_target(&mut parts.senses, &sw, now).is_some();
    Some(Inputs { eye_rotation, desired_swim_depth, has_target })
}

/// port: Rust.Ai.Gen2.Scientist2FSM.Hurt
/// port: Rust.Ai.Gen2.Scientist2FSM_Shotgun.Hurt
/// `BaseNPC2.Hurt`'s `NoteAttacker`, then the components': `SenseComponent.Hurt`, the FSM's.
// TODO(exact): NoteAttacker belongs before BaseCombatEntity.Hurt (and its OnEntityTakeDamage hook)
#[crate::probe::hit]
pub(crate) fn on_hurt(world: &mut World, e: Entity, info: &mut HitInfo) {
    let Some(mut brain) = world.get_entity_mut(e).ok().and_then(|mut m| m.take::<Sci2Brain>()) else { return };
    let now = crate::clocks::vanilla::time(world);
    let attacker = info.initiator.and_then(|a| world.get::<Networkable>(a)).map(|n| n.id.0);
    if let (Some(aid), Some(ai)) = (attacker, world.remove_resource::<Ai>()) {
        if let Some(parts) = brain.parts.as_mut().map(Excl::get_mut) {
            senses_hurt(world, e, &ai, parts, aid, now);
        }
        world.insert_resource(ai);
    }
    let hurt = brain.handles.hurt;
    brain.fsm.trigger(now, hurt, Some(Payload::default()));
    let pack = brain.parts.as_mut().and_then(|p| p.get_mut().backpack.as_mut());
    let blown = pack.and_then(|p| backpack::hurt(world, p, info).then(|| p.explosion.clone()));
    world.entity_mut(e).insert(brain);
    if let Some(explosion) = blown {
        backpack::blow_up(world, e, &explosion, info);
    }
}

fn senses_hurt(world: &mut World, e: Entity, ai: &Ai, parts: &mut Parts, attacker: u64, now: f64) {
    let Some(me) = owner(world, e, parts, now) else { return };
    npc_target::ask(world, ai, e, &parts.senses, [attacker], now);
    let mut lent = crate::rand::lend::lend(world);
    let sw = ServerSight { me: Some(e), ..ServerSight::new(world, ai) };
    if let Some(f) = sw.facts(attacker) {
        parts.senses.note_attacker(&f, me.id, now);
    }
    let draw = || crate::rand::with_scope(&mut lent.0, Some(me.id), |w| crate::rand::range(w, "SenseComponent.Hurt", 0.0, 360.0));
    parts.sight.hurt(&mut parts.senses, &sw, &me, attacker, draw);
    crate::rand::lend::give_back(world, lent);
}
