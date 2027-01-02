//! What a safe zone does to a hit on a `BasePlayer`, a player's or an NPC's: `BasePlayer.OnAttacked`'s and `Hurt`'s rules.
//! No combat zones inside safe zones (`TriggerSafeZoneOverride`): none are ported.

use bevy_ecs::prelude::*;

use super::hit::HitInfo;
use super::state::{is_hostile, mark_hostile_for};
use crate::entity::bounds::position;
use crate::entity::player::Player;
use crate::world::safe_zone_trigger::in_safe_zone;
use crate::world::safe_zones::SafeZones;

/// How long an attack from or into a safe zone counts as hostile, in seconds.
const HOSTILE_SECONDS: f32 = 300.0;

/// port: BasePlayer.ManuallyCheckSafezone
/// The zone triggers a zero-radius `OverlapSphere` at the player's feet finds.
#[crate::probe::hit]
pub fn manually_check_safezone(world: &World, e: Entity) -> bool {
    let at = position(world, e).unwrap_or_default();
    world.get_resource::<SafeZones>().is_some_and(|z| z.0.iter().any(|z| z.touches(at, 0.0)))
}

/// `BasePlayer.OnAttacked`'s start: in a safe zone nobody else hurts who isn't hostile.
pub fn spare_victim(world: &World, e: Entity, info: &mut HitInfo) {
    let other = info.initiator.is_some_and(|i| i != e);
    if other && in_safe_zone(world, e) && manually_check_safezone(world, e) && !is_hostile(world, e) {
        info.damage_types.scale_all(0.0);
    }
}

/// `BasePlayer.Hurt`'s part: attacking from or into a safe zone is hostile, and a player in one hurts nobody. True: `Hurt`
/// ends here.
pub fn refuse_attacker(world: &mut World, e: Entity, info: &mut HitInfo) -> bool {
    let npc = |w: &World, i| crate::npc::is(w, i);
    let Some(by) = info.initiator.filter(|&i| i != e && (world.get::<Player>(i).is_some() || npc(world, i))) else { return false };
    let from_zone = in_safe_zone(world, by);
    if from_zone || in_safe_zone(world, e) {
        mark_hostile_for(world, by, HOSTILE_SECONDS);
    }
    let refused = from_zone && !npc(world, by);
    if refused {
        info.damage_types.scale_all(0.0);
    }
    refused
}
