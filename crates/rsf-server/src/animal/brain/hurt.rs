//! A brained animal hurt by an attacker: `BaseNPC2.Hurt` notes it, then its components' `Hurt`
//! (inside `BaseCombatEntity.Hurt`, before the damage): the senses' simulated sighting and
//! target switch, then the FSM's (`BasicAnimalFsm`'s `AttackedTrans`, `Wolf2FSM.Hurt`).

use bevy_ecs::prelude::*;
use rsf_ai::fsm::states::react::Hit;
use rsf_ai::vision::SightWorld;

use super::sight::{ServerSight, me};
use super::{Ai, Brain, Graph};
use crate::combat::hit::HitInfo;
use crate::entity::{Networkable, Transform};

/// port: BaseCombatEntity.Hurt(HitInfo) — `Components[j].Hurt(info)` for an animal, brained or restored:
/// after `ScaleDamage` and the melee/bleeding scales, before the damage, so a hit carries the scaled total.
#[crate::probe::hit]
pub fn components_hurt(world: &mut World, e: Entity, info: &mut HitInfo) {
    if world.get::<Brain>(e).is_some() {
        on_hurt(world, e, info);
    } else if crate::npc::sci2::is_brained(world, e) {
        crate::npc::sci2::on_hurt(world, e, info);
    } else {
        super::livestock::hurt::on_hurt(world, e, info);
    }
}

/// port: Rust.Ai.Gen2.BaseNPC2.Hurt
/// (with `SenseComponent.Hurt` and the FSM's `Hurt`.)
// TODO(exact): NoteAttacker belongs before BaseCombatEntity.Hurt (and its OnEntityTakeDamage hook)
#[crate::probe::hit]
fn on_hurt(world: &mut World, e: Entity, info: &HitInfo) {
    let Some(aid) = info.initiator.and_then(|a| world.get::<Networkable>(a)).map(|n| n.id.0) else { return };
    let Some(ai) = world.remove_resource::<Ai>() else { return };
    if let Some(mut brain) = world.entity_mut(e).take::<Brain>() {
        hurt(world, e, &ai, &mut brain, aid, info);
        world.entity_mut(e).insert(brain);
    }
    world.insert_resource(ai);
}

/// The payload's view of `info` (`Trans_Triggerable_HitInfo` keeps a copy).
pub(super) fn hit_of(info: &HitInfo, initiator: Option<u64>) -> Hit {
    let n = info.attack_normal();
    let d = &info.damage_types;
    Hit { attack_normal: [n.x, n.y, n.z], damage_total: d.total(), has_heat: d.has(crate::combat::damage::HEAT), initiator }
}

fn hurt(world: &mut World, e: Entity, ai: &Ai, brain: &mut Brain, aid: u64, info: &HitInfo) {
    let Some(parts) = brain.parts.as_mut().map(|p| p.get_mut()) else { return };
    let now = crate::clocks::vanilla::time(world);
    let pose = match &parts.agent {
        Some(a) => (a.position, a.rotation),
        None => {
            let Some(t) = world.get::<Transform>(e) else { return };
            let q = crate::math::unity::euler(rsf_physics::v3(t.rotation.x, t.rotation.y, t.rotation.z));
            ([t.position.x, t.position.y, t.position.z], [q.x, q.y, q.z, q.w])
        }
    };
    let Some(me) = me(world, e, pose, now) else { return };
    let uid = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0);
    super::npc_target::ask(world, ai, e, &parts.senses, [aid], now);
    let mut lent = crate::rand::lend::lend(world);
    let sw = ServerSight { me: Some(e), ..ServerSight::new(world, ai) };
    let facts = sw.facts(aid);
    if let Some(f) = &facts {
        parts.senses.note_attacker(f, me.id, now);
    }
    let draw = || crate::rand::with_scope(&mut lent.0, uid, |w| crate::rand::range(w, "SenseComponent.Hurt", 0.0, 360.0));
    parts.sight.hurt(&mut parts.senses, &sw, &me, aid, draw);
    let attacked = parts.senses.can_target(facts.as_ref(), now);
    let mut additive = None;
    match &mut brain.fsm {
        Graph::Predator(g) => {
            let mut draw = || crate::rand::with_scope(&mut lent.0, uid, |w| crate::rand::value_after_recorded(w, "Wolf2FSM.Hurt"));
            let non_npc_player = facts.as_ref().is_some_and(rsf_ai::senses::Facts::non_npc_player);
            let mut env = super::predator_hurt::HurtFacts { now, can_target: attacked, non_npc_player, draw: &mut draw, additive: false };
            super::predator_hurt::hurt(g, &mut env, hit_of(info, Some(aid)));
            if env.additive {
                additive = parts.prefab.croc.as_ref().and_then(|c| c.weak_hit_additive.as_deref()).map(super::env::anim_hash);
            }
        }
        // CritterAnimalFSM has no Hurt override (no AttackedTrans)
        Graph::Animal(fsm) => {
            if attacked && let Some(t) = brain.handles.attacked {
                fsm.trigger(now, t, None);
                if fsm.current != Some(brain.handles.dead) {
                    fsm.force_tick();
                }
            }
        }
    }
    crate::rand::lend::give_back(world, lent);
    if let Some(hash) = additive {
        let rpc = world.resource::<crate::truth::StringPool>().get("CL_PlayAdditiveMontage");
        crate::entity::rpc::rpc_to_group(world, e, rpc, hash.to_le_bytes().to_vec());
    }
}
