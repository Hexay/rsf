//! Slots, NPC interaction and the lock permission.

use serde_json::Value;

use super::slot::{CENTER_DECORATION, LOCK, LOWER_CENTER_DECORATION, UPPER_MODIFIER};
use super::{Door, DoorEnv};
use crate::env::traced;

/// port: Door.HasSlot — the closer takes `UpperModifier` (always there); `CenterDecoration` and
/// `LowerCenterDecoration` (knocker) per prefab.
pub fn has_slot(env: &mut dyn DoorEnv, d: &Door, slot: i32) -> bool {
    traced(env, "Door.HasSlot", d.id, &[("slot", Value::from(slot))], |_| {
        (slot == LOCK && d.def.can_take_lock)
            || slot == UPPER_MODIFIER
            || (slot == CENTER_DECORATION && d.def.can_take_closer)
            || (slot == LOWER_CENTER_DECORATION && d.def.can_take_knocker)
    })
}

/// port: Door.InitializeNpcInteraction — a door that can take a lock is never NPC-openable (the
/// slot, not a lock in it); the nav volumes and the NPC trigger box are the engine's.
pub fn initialize_npc_interaction(env: &mut dyn DoorEnv, d: &mut Door) {
    traced(env, "Door.InitializeNpcInteraction", d.id, &[], |env| {
        if has_slot(env, d, LOCK) {
            d.can_npc_open = false;
        }
    })
}

/// port: Door.get_IsNpcOpenable
pub fn is_npc_openable(env: &mut dyn DoorEnv, d: &Door) -> bool {
    traced(env, "Door.get_IsNpcOpenable", d.id, &[], |_| d.can_npc_open && !d.def.is_security_door)
}

/// port: Door.GetPlayerLockPermission — no lock: anyone.
pub fn get_player_lock_permission(env: &mut dyn DoorEnv, d: &Door, player: u64) -> bool {
    traced(env, "Door.GetPlayerLockPermission", d.id, &[("player", Value::from(player))], |env| {
        let Some(lock) = env.lock(d) else { return true };
        traced(env, "BaseLock.GetPlayerLockPermission", lock, &[("player", Value::from(player))], |env| {
            env.lock_permission(lock, player)
        })
    })
}
