//! A brained animal hurt by an attacker: `BaseNPC2.Hurt` notes it, then its components' `Hurt`
//! (inside `BaseCombatEntity.Hurt`, before the damage): the senses' simulated sighting and
//! target switch, `BasicAnimalFsm`'s `AttackedTrans`.

use bevy_ecs::prelude::*;
use rsf_ai::vision::SightWorld;

use super::sight::{ServerSight, me};
use super::{Ai, Brain};
use crate::entity::{Networkable, Transform};
use crate::sim::SimTime;

/// port: Rust.Ai.Gen2.BaseNPC2.Hurt
/// (with `SenseComponent.Hurt` and `BasicAnimalFsm.Hurt`.)
#[crate::probe::hit]
pub fn on_hurt(world: &mut World, e: Entity, attacker: Option<Entity>) {
    let Some(aid) = attacker.and_then(|a| world.get::<Networkable>(a)).map(|n| n.id.0) else { return };
    let Some(ai) = world.remove_resource::<Ai>() else { return };
    if let Some(mut brain) = world.entity_mut(e).take::<Brain>() {
        hurt(world, e, &ai, &mut brain, aid);
        world.entity_mut(e).insert(brain);
    }
    world.insert_resource(ai);
}

fn hurt(world: &mut World, e: Entity, ai: &Ai, brain: &mut Brain, aid: u64) {
    let Some(parts) = brain.parts.as_mut().map(|p| p.get_mut()) else { return };
    let now = world.resource::<SimTime>().now.as_secs_f64();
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
    crate::rand::lend::give_back(world, lent);
    // CritterAnimalFSM has no Hurt override (no AttackedTrans)
    if attacked && let Some(t) = brain.handles.attacked {
        brain.fsm.trigger(now, t, None);
        if brain.fsm.current != Some(brain.handles.dead) {
            brain.fsm.force_tick();
        }
    }
}
