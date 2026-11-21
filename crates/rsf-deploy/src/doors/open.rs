//! The open state machine: `SetOpen` and its callers, `OnFlagsChanged` (the animator's `Busy`, the
//! closer's `Think`), the vehicle push-box invokes.

use serde_json::Value;

use super::flags::{BUSY, LOCKED, OPEN};
use super::{Door, DoorEnv, closer};
use crate::env::traced;

/// port: Door.SetOpen — the security door's nav link is the engine's.
pub fn set_open(env: &mut dyn DoorEnv, d: &mut Door, open: bool, suppress_blockage_checks: bool) {
    let args = [("open", Value::from(open)), ("suppressBlockageChecks", Value::from(suppress_blockage_checks))];
    traced(env, "Door.SetOpen", d.id, &args, |env| {
        env.set_flag(d, OPEN, open, false);
        env.send_network_update_immediate(d.id);
        if !suppress_blockage_checks && (!open || d.def.check_phys_boxes_on_open) {
            start_checking_for_blockages(env, d, open);
        }
    })
}

/// port: Door.StartCheckingForBlockages — the push boxes' enable/disable at 10 % and 80 % of the
/// clip (the boxes themselves are engine triggers).
pub fn start_checking_for_blockages(env: &mut dyn DoorEnv, d: &Door, opening: bool) {
    if !d.def.vehicle_push_boxes {
        return;
    }
    let len = if opening { d.def.open_anim_length } else { d.def.close_anim_length };
    env.invoke(d.id, "EnableVehiclePhysBoxes", len * 0.1);
    env.invoke(d.id, "DisableVehiclePhysBox", len * 0.8);
}

/// port: Door.CloseRequest
pub fn close_request(env: &mut dyn DoorEnv, d: &mut Door) {
    traced(env, "Door.CloseRequest", d.id, &[], |env| set_open(env, d, false, false))
}

/// port: Door.ForceOpenNPCDoor
pub fn force_open_npc_door(env: &mut dyn DoorEnv, d: &mut Door) {
    traced(env, "Door.ForceOpenNPCDoor", d.id, &[], |env| {
        set_open(env, d, true, false);
        env.invoke(d.id, "CloseRequest", 5.0);
    })
}

/// port: Door.SetLocked — vanilla clears `Locked` whatever `locked` says.
pub fn set_locked(env: &mut dyn DoorEnv, d: &mut Door, locked: bool) {
    traced(env, "Door.SetLocked", d.id, &[("locked", Value::from(locked))], |env| {
        env.set_flag(d, LOCKED, false, false);
        env.send_network_update_immediate(d.id);
    })
}

/// port: Door.OnFlagsChanged
/// port: AnimatedBuildingBlock.OnFlagsChanged — `d.flags` is `next` already. Colliders, disabled explosives, room occlusion and nav gates are the engine's.
pub fn on_flags_changed(env: &mut dyn DoorEnv, d: &mut Door, old: i32, next: i32) {
    traced(env, "Door.OnFlagsChanged", d.id, &[("old", Value::from(old)), ("next", Value::from(next))], |env| {
        update_animation_parameters(env, d, false);
        if let Some(c) = env.closer(d) {
            closer::think(env, &c);
        }
    })
}

/// port: AnimatedBuildingBlock.UpdateAnimationParameters — a change of the open state starts the
/// animator (`Busy`, with a network update); `init` (ServerInit, PostServerLoad) or the first call
/// snaps it to the end state (`PutAnimatorToSleep`: `Busy` off). Gotcha: `animatorNeedsInitializing`
/// clears only after the nested `OnFlagsChanged` a flag change runs.
pub fn update_animation_parameters(env: &mut dyn DoorEnv, d: &mut Door, init: bool) {
    crate::env::mark("AnimatedBuildingBlock.UpdateAnimationParameters");
    let open = d.has(OPEN);
    let start = d.anim_needs_init || d.anim_open != open;
    let snap = d.anim_needs_init || init;
    if start {
        d.anim_open = open;
        env.set_flag(d, BUSY, !snap, true);
    } else if snap {
        env.set_flag(d, BUSY, false, true);
    }
    d.anim_needs_init = false;
}
