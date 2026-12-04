//! The bite state's damage (`State_AnimalBite.DoDamage`, invoked from `ScheduleDamage`).

use bevy_ecs::prelude::*;
use rsf_ai::life::record::f32_hex;
use rsf_ai::math::{self, V3};
use rsf_ai::prefab::Prefab;

use crate::combat::hit::HitInfo;
use crate::entity::{NetId, NetIndex, Transform};

/// The bite state's `Damage`, `Range`, `AttackOffset` (its record: the state with
/// `DamageAtClipFraction`); `DamageType` is `Bite` for every species seen.
pub struct BiteParams {
    pub damage: f32,
    pub range: f32,
    pub offset: V3,
}

pub fn params(p: &Prefab) -> BiteParams {
    let rec = p.states.values().find(|r| r.pre.contains_key("DamageAtClipFraction"));
    let f = |k: &str, or: f32| rec.and_then(|r| r.pre.get(k)).and_then(f32_hex).unwrap_or(or);
    BiteParams { damage: f("Damage", 20.0), range: f("Range", 0.0), offset: rec.and_then(|r| r.pre_v3("AttackOffset")).unwrap_or_default() }
}

/// port: Rust.Ai.Gen2.State_AnimalBite.DoDamage
/// `target` = `FindTarget`'s; the owner at `pose` (`ServerPosition`, rotation).
#[crate::probe::hit]
pub fn do_damage(world: &mut World, owner: Entity, target: u64, b: &BiteParams, pose: (V3, [f32; 4])) {
    let Some(t) = world.resource::<NetIndex>().0.get(&NetId(target)).copied() else { return };
    let Some(at) = world.get::<Transform>(t).map(|x| x.position) else { return };
    let at = [at.x, at.y, at.z];
    let from = math::add(pose.0, math::rotate(pose.1, b.offset));
    if b.range > 0.0 && math::distance(at, from) > b.range {
        return;
    }
    let v = |p: V3| rsf_physics::v3(p[0], p[1], p[2]);
    let mut info = HitInfo::new_damage(Some(owner), t, crate::combat::damage::BITE, b.damage, v(at), v(pose.0));
    crate::melee::on_attacked(world, t, &mut info);
}

/// A due bite: the biter, its net id (the draws' scope), its senses, bite and pose then.
type DueBite = (Entity, Option<u64>, rsf_ai::senses::Senses, BiteParams, (V3, [f32; 4]));

/// InvokeHandler.LateUpdate's slot: the brains' due `ScheduleDamage` invokes (`DoDamage`). InvokeHandler
/// (`[DefaultExecutionOrder(-1275)]`) runs in LateUpdate, after ServerMgr.Update's
/// `FSMComponent.defaultWorkQueue.RunList(FSMComponent.frameBudgetMs)` (ServerMgr.cs:1283): a bite
/// lands after the frame's whole FSM queue, at the pose its tick left, unless that tick left the bite
/// state: `State_AnimalBite.OnStateExit`'s `Owner.CancelInvoke(DoDamageAction)` (`bite_at` cleared,
/// env.rs). Draws stay keyed to the biter.
pub fn land_due(world: &mut World) {
    let now = crate::clocks::vanilla::time(world);
    let due: Vec<DueBite> =
        crate::entity::net_cached::with_query::<(Entity, &mut super::Brain, &Transform, Option<&crate::entity::Networkable>), (), _>(world, |q, w| {
            q.iter_mut(w)
                .filter_map(|(e, mut b, tf, n)| {
                    let parts = b.parts.as_mut()?.get_mut();
                    parts.bite_at.take_if(|t| now >= *t)?;
                    Some((e, n.map(|n| n.id.0), parts.senses.clone(), params(&parts.prefab), super::host::pose_of(parts, tf)))
                })
                .collect()
        });
    if due.is_empty() {
        return;
    }
    for (e, uid, senses, b, pose) in due {
        crate::rand::with_scope(world, uid, |w| {
            let Some(ai) = w.remove_resource::<super::Ai>() else { return };
            let t = super::sight::target_facts(w, e, &ai, &senses).map(|f| f.id);
            w.insert_resource(ai);
            if let Some(t) = t {
                do_damage(w, e, t, &b, pose);
            }
        });
    }
}
