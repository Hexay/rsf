//! `NPCDoorTriggerBox`: the trigger child `InitializeNpcInteraction` gives an NPC-openable door
//! (layer 18, box of side `AI.npc_door_trigger_size`, in the static `AllDoors` grid). The trigger
//! volume, its enter events and the grid are the engine's.

use super::flags::{LOCKED, OPEN};
use super::{Door, DoorEnv, open::set_open};

/// `LayerMask.NameToLayer("Player (Server)")`.
pub const PLAYER_SERVER_LAYER: i32 = 17;

/// port: NPCDoorTriggerBox.OnTriggerEnter
/// `layer` / `npc` = the entering collider's layer and its `BasePlayer.IsNpc` (None: no
/// BasePlayer). Gotcha: vanilla tests `layer & 17` (layer numbers, not a mask): any layer sharing
/// a bit with 17 passes.
pub fn on_trigger_enter(env: &mut dyn DoorEnv, d: &mut Door, layer: i32, npc: Option<bool>) {
    let sec = d.def.is_security_door;
    if d.has(LOCKED) || (!sec && d.has(OPEN)) || (sec && !d.has(OPEN)) {
        return;
    }
    if layer & PLAYER_SERVER_LAYER > 0 && npc == Some(true) && !sec {
        set_open(env, d, true, false);
    }
}

/// port: NPCDoorTriggerBox.TryOpenDoorFor
/// `dist` = the entity to the trigger's centre; `trigger_size` = `AI.npc_door_trigger_size`.
pub fn try_open_door_for(env: &mut dyn DoorEnv, d: &mut Door, dist: f32, trigger_size: f32) -> bool {
    if d.has(LOCKED) || d.has(OPEN) || d.def.is_security_door || dist > trigger_size * 2.0 {
        return false;
    }
    set_open(env, d, true, false);
    true
}
