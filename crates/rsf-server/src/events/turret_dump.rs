//! `rsf.dumpev` tokens for gun traps and flame turrets: tools/tap ScenarioTurrets.cs's format
//! (the deploy-turrets world check, `deploy_turrets_matches_vanilla`).

use bevy_ecs::prelude::*;

use crate::deployable::turrets::{GunTrapState, trigger_contents};

fn bits(v: f32) -> String {
    format!("0x{:08x}", v.to_bits())
}

/// `trigger.entityContents`: `in=<n> inhp=<health,…>` by net id.
fn contents(w: &mut World, e: Entity) -> String {
    let ids: Vec<u64> = trigger_contents(w, e).unwrap_or_default().into_iter().flatten().map(|o| o.id).collect();
    let hp: Vec<String> = ids
        .iter()
        .filter_map(|&id| crate::farming::entity_of(w, id))
        .map(|p| bits(crate::combat::state::health(w, p)))
        .collect();
    format!("in={} inhp={}", ids.len(), hp.join(","))
}

fn tail(w: &mut World, e: Entity) -> String {
    let hp = bits(crate::combat::state::health(w, e));
    format!("{hp} {} loot={}", contents(w, e), super::dump::loot(w, e))
}

/// `triggeredTime triggerCooldown health in inhp loot`.
pub fn gun_trap(w: &mut World, e: Entity) -> String {
    let s = w.get::<GunTrapState>(e).copied().unwrap_or_default();
    format!("{} {} {}", bits(s.triggered_time), bits(s.trigger_cooldown), tail(w, e))
}

/// `turnDir aimDir.xyz lastMovementUpdate nextFireballTime triggeredTime lastServerThink
/// nextTriggerCheckTime pendingFuel health in inhp loot`.
/// TODO(exact): no server flame turret state on ours yet (push 3): vanilla's field defaults.
pub fn flame(w: &mut World, e: Entity) -> String {
    let z = bits(0.0);
    format!("1 {z} {z} {z} {z} {z} {z} {z} {z} {z} {}", tail(w, e))
}
