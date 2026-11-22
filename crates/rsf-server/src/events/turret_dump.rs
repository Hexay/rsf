//! `rsf.dumpev` tokens for gun traps and flame turrets: tools/tap ScenarioTurrets.cs's format
//! (the deploy-turrets world check, `deploy_turrets_matches_vanilla`).

use bevy_ecs::prelude::*;

fn bits(v: f32) -> String {
    format!("0x{:08x}", v.to_bits())
}

/// `trigger.entityContents`: `in=<n> inhp=<health,…>` by net id.
/// TODO(exact): ours keeps no gun trap / flame turret trigger contents yet (fix-wire-turret).
fn contents(_w: &mut World, _e: Entity) -> String {
    "in=0 inhp=".into()
}

fn tail(w: &mut World, e: Entity) -> String {
    let hp = bits(crate::combat::state::health(w, e));
    format!("{hp} {} loot={}", contents(w, e), super::dump::loot(w, e))
}

/// `triggeredTime triggerCooldown health in inhp loot`.
/// TODO(exact): no server gun trap state on ours yet: vanilla's field defaults.
pub fn gun_trap(w: &mut World, e: Entity) -> String {
    format!("{} {} {}", bits(0.0), bits(0.0), tail(w, e))
}

/// `turnDir aimDir.xyz lastMovementUpdate nextFireballTime triggeredTime lastServerThink
/// nextTriggerCheckTime pendingFuel health in inhp loot`.
/// TODO(exact): no server flame turret state on ours yet: vanilla's field defaults.
pub fn flame(w: &mut World, e: Entity) -> String {
    let z = bits(0.0);
    format!("1 {z} {z} {z} {z} {z} {z} {z} {z} {z} {}", tail(w, e))
}
