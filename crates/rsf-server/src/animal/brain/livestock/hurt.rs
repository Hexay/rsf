//! A hit on a restored animal, before the damage (`BaseCombatEntity.Hurt`), in brain/hurt.rs's
//! order: `BaseNPC2.Hurt`'s `NoteAttacker`, `SenseComponent.Hurt`, `LivestockAnimalFSM.Hurt`, then
//! `LivestockAnimal.Hurt`'s own side (after `base.Hurt`; defence.rs) and the mates it alerts.

use bevy_ecs::prelude::*;
use rsf_ai::livestock_fsm::{self, Hit};
use rsf_ai::vision::SightWorld;

use super::super::Ai;
use super::super::sight::{ServerSight, me};
use super::defence;
use super::env_owner::entity_of;
use super::host::Ls;
use crate::combat::hit::HitInfo;
use crate::entity::Networkable;

/// The shadow's half of `on_hurt` (brain/hurt.rs), for an animal without a brain: read-only.
pub fn on_hurt(world: &World, e: Entity, info: &HitInfo) {
    let Some(aid) = info.initiator.and_then(|a| world.get::<Networkable>(a)).map(|n| n.id.0) else { return };
    let mut calls = Vec::new();
    super::with_animal(world, e, |fsm, ls, trace, ai| {
        // inside: attack_normal is a probe-hit port, counted only on a restored animal's hurt
        let n = info.attack_normal();
        let hit = Hit { attack_normal: [n.x, n.y, n.z], damage_total: info.damage_types.total() };
        trace.hit(ls.id, aid, ls.h.now);
        if let Some(ai) = ai {
            senses(world, ai, ls, aid);
        }
        if let Some((hurt, turn, bull)) = ls.b.as_ref().map(|b| (b.react.hurt.clone(), b.react.turn.clone(), b.react.bull_stands_ground_above)) {
            let h = ls.handles;
            ls.hit = Some(hit);
            livestock_fsm::hurt(ls, fsm, &h, &hurt, &turn, bull, Some(&hit), ());
        }
        calls = defence::victim_hurt(world, ai, ls, Some(aid));
    });
    for c in calls {
        if let Some(m) = entity_of(world, c.mate()) {
            super::with_animal(world, m, |_, ls, trace, ai| {
                let was = ls.h.parts.senses.target;
                defence::mate_call(world, ai, ls, c);
                if ls.h.parts.senses.target != was {
                    trace.target(ls.id, ls.h.parts.senses.target, ls.h.now);
                }
            });
        }
    }
}

fn senses(world: &World, ai: &Ai, ls: &mut Ls, aid: u64) {
    let now = ls.h.now;
    let pose = ls.h.parts.agent.as_ref().map_or(ls.h.pose, |g| (g.position, g.rotation));
    let Some(me) = me(world, ls.entity, pose, now) else { return };
    let sw = ServerSight { me: Some(ls.entity), ..ServerSight::new(world, ai) };
    let facts = sw.facts(aid);
    let p = &mut ls.h.parts;
    if let Some(f) = &facts {
        p.senses.note_attacker(f, me.id, now);
    }
    let rand = &mut ls.h.rand.0;
    p.sight.hurt(&mut p.senses, &sw, &me, aid, || crate::rand::range(rand, "SenseComponent.Hurt", 0.0, 360.0));
}
