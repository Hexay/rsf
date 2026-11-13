//! Scenario hooks (data/scenarios/npc-combat.txt) on players and NPCs, as tools/tap's reflection
//! resolves them: an NPC's `Hurt <amount> <DamageType> [attacker]` (BaseCombatEntity's overload),
//! `EndSleeping`, and `rsf.set <tag> _health <value>`.

use bevy_ecs::prelude::*;

use crate::entity::player::Player;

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
            crate::combat::hurt_call::hurt_amount(world, e, amount, ty, attacker, true);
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
