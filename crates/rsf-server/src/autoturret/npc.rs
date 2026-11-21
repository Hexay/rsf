//! `NPCAutoTurret`'s constant overrides of AutoTurret's virtuals. TargetScanRate, CheckPeekers
//! and HasAmmo have no server caller in 26139947 (kept for the ledger and mods).

use bevy_ecs::prelude::{Entity, World};

use crate::deployable::ctx;

fn npc(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "NPCAutoTurret")
}

/// port: NPCAutoTurret.GetMaxAngleForEngagement — 15; AutoTurret's 1.
#[crate::probe::hit]
pub fn get_max_angle_for_engagement(world: &World, e: Entity) -> f32 {
    if npc(world, e) { crate::clocks::sentry::fire::MAX_ENGAGE_ANGLE } else { 1.0 }
}

/// port: NPCAutoTurret.HasFallbackWeapon — AutoTurret's false.
#[crate::probe::hit]
pub fn has_fallback_weapon(world: &World, e: Entity) -> bool {
    npc(world, e)
}

/// port: NPCAutoTurret.TargetScanRate — AutoTurret's 1.
#[crate::probe::hit(vector = skip("no server caller in 26139947"))]
pub fn target_scan_rate(world: &World, e: Entity) -> f32 {
    if npc(world, e) { 1.25 } else { 1.0 }
}

/// port: NPCAutoTurret.CheckPeekers — AutoTurret's true.
#[crate::probe::hit(vector = skip("no server caller in 26139947"))]
pub fn check_peekers(world: &World, e: Entity) -> bool {
    !npc(world, e)
}

/// port: NPCAutoTurret.HasAmmo — always (its own virtual, not AutoTurret's).
#[crate::probe::hit(vector = skip("no server caller in 26139947"))]
pub fn has_ammo() -> bool {
    true
}
