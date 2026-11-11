//! `rsf.call` on doors for `+rsf.scenario` (data/scenarios/doors.txt): the open state machine,
//! `SetSlot`, and the predicates the vectors check.

use bevy_ecs::prelude::*;
use rsf_deploy::doors;

use super::door_model::{WorldEnv, model, with_door};
use super::slots;
use crate::deployable::ctx;

fn reply(b: bool) -> String {
    if b { "True".into() } else { "False".into() }
}

/// `BaseEntity.Slot` by name.
fn slot(name: &str) -> Option<i32> {
    ["Lock", "FireMod", "UpperModifier", "MiddleModifier", "LowerModifier", "CenterDecoration", "LowerCenterDecoration", "StorageMonitor"]
        .iter()
        .position(|s| s.eq_ignore_ascii_case(name))
        .map(|i| i as i32)
}

/// `None`: not a door method (or `e` is no door). `first`/`second`: the tagged entities of the
/// first two arguments.
pub fn call(world: &mut World, e: Entity, method: &str, args: &[String], first: Option<Entity>, second: Option<Entity>) -> Option<String> {
    let flag = |i: usize| args.get(i).is_some_and(|a| a.eq_ignore_ascii_case("true"));
    let d = model(world, e)?;
    let player = first.map(|p| ctx::net_id(world, p));
    let child = second.map(|c| crate::entity::NetId(ctx::net_id(world, c)));
    let slot_arg = args.first().and_then(|a| slot(a));
    Some(match method {
        "SetOpen" => {
            with_door(world, e, |env, d| doors::set_open(env, d, flag(0), flag(1)));
            String::new()
        }
        "CloseRequest" => {
            with_door(world, e, |env, d| doors::close_request(env, d));
            String::new()
        }
        "ForceOpenNPCDoor" => {
            with_door(world, e, |env, d| doors::force_open_npc_door(env, d));
            String::new()
        }
        "SetLocked" => {
            with_door(world, e, |env, d| doors::set_locked(env, d, flag(0)));
            String::new()
        }
        "SetSlot" => match (slot_arg, child) {
            (Some(s), Some(c)) => {
                slots::set_slot(world, e, s, Some(c));
                String::new()
            }
            _ => "rsf.call: SetSlot <slot> <tag>".into(),
        },
        "HasSlot" => reply(slot_arg.is_some_and(|s| doors::has_slot(&mut WorldEnv(world), &d, s))),
        "get_IsNpcOpenable" => reply(doors::is_npc_openable(&mut WorldEnv(world), &d)),
        "GetPlayerLockPermission" => match player {
            Some(p) => reply(doors::get_player_lock_permission(&mut WorldEnv(world), &d, p)),
            None => "rsf.call: no player".into(),
        },
        _ => return None,
    })
}
