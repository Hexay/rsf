//! Scenario hooks (data/scenarios/npc-combat.txt) on players and NPCs, as tools/tap's reflection
//! resolves them: an NPC's `Hurt <amount> <DamageType> [attacker]` (BaseCombatEntity's overload),
//! `EndSleeping`, and `rsf.set <tag> _health <value>`.

use bevy_ecs::prelude::*;

use crate::combat::hit::HitInfo;
use crate::entity::player::Player;

/// port: BaseCombatEntity.Hurt(float,DamageType,BaseEntity,bool)
/// `HitInfo.Init` at our position, `UseProtection`, then the type's `Hurt(HitInfo)`.
#[crate::probe::hit]
fn hurt(world: &mut World, e: Entity, amount: f32, ty: usize, attacker: Option<Entity>) {
    let at = crate::entity::bounds::position(world, e).unwrap_or_default();
    let start = attacker.and_then(|a| crate::entity::bounds::position(world, a)).unwrap_or_default();
    let mut info = HitInfo::new_damage(attacker, e, ty, amount, at, start);
    info.use_protection = true;
    super::damage::hurt(world, e, &mut info);
}

/// `rsf.call` on a player or NPC; None = not one of these methods.
pub fn call(world: &mut World, e: Entity, method: &str, args: &[String], attacker: Option<Entity>) -> Option<bool> {
    match method {
        "EndSleeping" if world.get::<Player>(e).is_some() => {
            crate::entity::player::end_sleeping(world, e);
            Some(true)
        }
        "Hurt" if crate::npc::is(world, e) => {
            let amount = args.first()?.parse::<f32>().ok()?;
            let ty = args.get(1).map_or(Some(0), |t| crate::truth::fields::damage_type(t))?;
            hurt(world, e, amount, ty, attacker);
            Some(true)
        }
        _ => None,
    }
}

/// `rsf.set <tag> _health <value>`: the raw field, no network update.
pub fn set(world: &mut World, e: Entity, field: &str, value: &str) -> Option<bool> {
    if field != "_health" {
        return None;
    }
    let Ok(v) = value.parse::<f32>() else { return Some(false) };
    match world.get_mut::<Player>(e) {
        Some(mut p) => p.health = v,
        None => crate::combat::hurt::set_health(world, e, v),
    }
    Some(true)
}
