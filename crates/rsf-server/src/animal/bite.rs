//! An animal's pinned bite landing (`State_AnimalBite.DoDamage`) or eating loop on a corpse
//! (`State_EatFood`).

use bevy_ecs::prelude::*;

use super::pins::BitePin;
use crate::combat::hit::HitInfo;
use crate::entity::player::Player;
use crate::entity::{Networkable, Transform};

/// The bite's target: a pinned net id, or (0) the pinned userid's player: vanilla's victim id when
/// it is that player here (a saved one keeps its id), else the one nearest the pinned position
/// (a userid can own several players: hunt-2/s28 user 1), else the first.
fn target(world: &mut World, b: &BitePin) -> Option<Entity> {
    let index = crate::entity::id_pins::pinned_entity;
    if b.target != 0 {
        return index(world, b.target);
    }
    let mine = |w: &World, e: Entity| w.get::<Player>(e).is_some_and(|p| b.userid == 0 || p.userid == b.userid);
    if let Some(e) = index(world, b.victim).filter(|&e| b.victim != 0 && mine(world, e)) {
        return Some(e);
    }
    let at = b.pos.map(|[x, y, z]| rsf_physics::v3(x, y, z));
    let mut q = world.query::<(Entity, &Networkable, &Player, &Transform)>();
    let dist = |t: &Transform| at.map_or(0.0, |a| (rsf_physics::Vec3::from(t.position) - a).length());
    q.iter(world)
        .filter(|(_, _, p, _)| b.userid == 0 || p.userid == b.userid)
        .min_by(|a, c| dist(a.3).total_cmp(&dist(c.3)).then(a.1.id.cmp(&c.1.id)))
        .map(|(e, _, _, _)| e)
}

/// port: State_AnimalBite.DoDamage — `target.OnAttacked(Damage, DamageType, Owner)`
/// (BaseCombatEntity.OnAttacked(float,DamageType,BaseEntity,bool): `HitInfo.Init` at the target's
/// position, `PointStart` the attacker's). Whether the bite connected (`FindTarget`, `Range`) is
/// the recording's: only bites that landed are pinned. No shield blocking. An attacker no client
/// saw (not spawned here) still bites: no initiator, `PointStart` the target's.
#[crate::probe::hit]
pub fn bite(world: &mut World, b: &BitePin) {
    if herd_blown(world, b) {
        return;
    }
    let attacker = crate::entity::id_pins::pinned_entity(world, b.attacker);
    let Some(t) = target(world, b) else {
        tracing::debug!(target: "rsf_server::validate", "bite {} → {}: target not spawned", b.attacker, b.target);
        return;
    };
    let pos = |e: Entity| world.get::<Transform>(e).map_or(rsf_physics::Vec3::ZERO, |t| t.position.into());
    let from = pos(attacker.unwrap_or(t));
    let mut info = HitInfo::new_damage(attacker, t, b.damage_type, b.damage, pos(t), from);
    crate::melee::on_attacked(world, t, &mut info);
    if let Some(a) = attacker.filter(|&a| has_tiger_fsm(world, a)) {
        deadly_attack_landed(world, a, t);
    }
}

/// `TigerFSM` attacks with `State_DeadlyAttack`.
fn has_tiger_fsm(world: &World, e: Entity) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("Tiger") || p.is("Panther"))
}

/// `State_DeadlyAttack.DoDamage` after its `OnAttacked`: the impact sound to the owner's group, a player pushed away.
fn deadly_attack_landed(world: &mut World, a: Entity, t: Entity) {
    let sound = world.resource::<crate::truth::StringPool>().get("RPC_PlayNPCAttackImpactSound");
    crate::entity::rpc::rpc_to_group(world, a, sound, Vec::new());
    if world.get::<Player>(t).is_none() || crate::npc::is(world, t) {
        return;
    }
    let at = |e: Entity| world.get::<Transform>(e).map_or([0.0; 3], |t| [t.position.x, t.position.y, t.position.z]);
    let q = crate::entity::bounds::rotation_of(world, a);
    let q = [q.x, q.y, q.z, q.w];
    let (right, forward) = (rsf_ai::math::rotate(q, [1.0, 0.0, 0.0]), rsf_ai::math::rotate(q, [0.0, 0.0, 1.0]));
    let [x, y, z] = rsf_ai::fsm::states::predator::deadly_push(at(a), right, forward, at(t));
    crate::entity::player_misc::do_push(world, t, crate::math::Vec3 { x, y, z }, false);
}

/// A livestock attacker with `herd_blow` records: `livestock::kick` lands its blows, so its probed
/// hit pinned here would land twice (siege-wire-s2-t1 wolf 26453). `LivestockAnimalFSM` has no
/// `State_AnimalBite`; its only hits are kick/kickBehind/headbutt `DoDamage`, all kick's.
fn herd_blown(world: &mut World, b: &BitePin) -> bool {
    let recorded = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.clocks.herd_blow.contains_key(&b.attacker.to_string()));
    recorded
        && crate::entity::id_pins::pinned_entity(world, b.attacker)
            .and_then(|e| world.get::<Networkable>(e))
            .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
            .is_some_and(|p| p.is("LivestockAnimal"))
}

/// How far from the recording's corpse position a corpse of ours (no ragdoll physics) may lie.
const EAT_RANGE: f32 = 3.0;

fn is_corpse(world: &World, e: Entity) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("BaseCorpse"))
}

/// The pinned net id when it is a corpse here (one from the save), else the corpse nearest the
/// pinned position.
fn eaten_corpse(world: &mut World, b: &BitePin) -> Option<Entity> {
    let by_id = crate::entity::id_pins::pinned_entity(world, b.target);
    if let Some(c) = by_id.filter(|&c| is_corpse(world, c)) {
        return Some(c);
    }
    let [x, y, z] = b.pos?;
    let p = rsf_physics::v3(x, y, z);
    let mut q = world.query::<(Entity, &Transform)>();
    let near: Vec<(Entity, f32)> = q
        .iter(world)
        .map(|(e, t)| (e, (rsf_physics::Vec3::from(t.position) - p).length()))
        .filter(|&(_, d)| d <= EAT_RANGE)
        .collect();
    near.into_iter()
        .filter(|&(e, _)| is_corpse(world, e))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// port: State_EatFood.OnStateUpdate — `baseCorpse.Hurt(2.5f)` each eating loop: `Hurt(HitInfo)`
/// directly (no OnAttacked: no gather, no removal-time reset), a corpse eaten to 0 dies (`Kill(Gib)`).
/// Which corpse and when is the recording's (no AI); a target that is not a corpse is skipped.
#[crate::probe::hit]
pub fn eat(world: &mut World, b: &BitePin) {
    let Some(c) = eaten_corpse(world, b) else {
        tracing::debug!(target: "rsf_server::validate", "eat → {}: no corpse there", b.target);
        return;
    };
    let at = world.get::<Transform>(c).map_or(rsf_physics::Vec3::ZERO, |t| t.position.into());
    let mut info = HitInfo::new_damage(None, c, b.damage_type, b.damage, at, rsf_physics::Vec3::ZERO);
    if crate::combat::structure::hurt(world, c, &mut info) == crate::combat::hurt::Outcome::Died {
        crate::melee::on_died(world, c, &info);
    }
}
