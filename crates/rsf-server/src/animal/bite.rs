//! An animal's pinned bite landing (`State_AnimalBite.DoDamage`).

use bevy_ecs::prelude::*;

use super::pins::BitePin;
use crate::combat::hit::HitInfo;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, Networkable, Transform};

/// The bite's target: a pinned net id, or (0) the player with the pinned userid, else the first.
fn target(world: &mut World, uid: u64, userid: u64) -> Option<Entity> {
    if uid != 0 {
        return world.resource::<NetIndex>().0.get(&NetId(uid)).copied();
    }
    let mut q = world.query::<(Entity, &Networkable, &Player)>();
    q.iter(world)
        .filter(|(_, _, p)| userid == 0 || p.userid == userid)
        .min_by_key(|(_, n, _)| n.id)
        .map(|(e, _, _)| e)
}

/// port: State_AnimalBite.DoDamage — `target.OnAttacked(Damage, DamageType, Owner)`
/// (BaseCombatEntity.OnAttacked(float,DamageType,BaseEntity,bool): `HitInfo.Init` at the target's
/// position, `PointStart` the attacker's). Whether the bite connected (`FindTarget`, `Range`) is
/// the recording's: only bites that landed are pinned. No shield blocking.
pub fn bite(world: &mut World, b: &BitePin) {
    let attacker = world.resource::<NetIndex>().0.get(&NetId(b.attacker)).copied();
    let (Some(attacker), Some(t)) = (attacker, target(world, b.target, b.userid)) else {
        tracing::debug!(target: "rsf_server::validate", "bite {} → {}: attacker or target not spawned", b.attacker, b.target);
        return;
    };
    let pos = |e: Entity| world.get::<Transform>(e).map_or(rsf_physics::Vec3::ZERO, |t| t.position.into());
    let mut info = HitInfo::new_damage(Some(attacker), t, b.damage_type, b.damage, pos(t), pos(attacker));
    crate::melee::on_attacked(world, t, &mut info);
}
