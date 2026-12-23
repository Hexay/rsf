//! `player.cinematic_play` / `_stop` / `_gesture` (`ServerUserVar`): the command sent back with
//! the caller's id behind it, to the caller (admin) or to everyone (`server.cinematic`).

use bevy_ecs::prelude::*;

use super::convars;
use crate::console::Arg;
use crate::entity::player::{Player, flags};

/// `false` when `sub` is none of them.
pub fn run(world: &mut World, player: Entity, sub: &str, arg: &Arg) -> bool {
    // `IsAdmin || IsDeveloper`: the player's flags, not the connection's auth level.
    let admin = world.get::<Player>(player).is_some_and(|p| p.has(flags::IS_ADMIN) || p.has(flags::IS_DEVELOPER));
    match sub {
        "cinematic_play" => cinematic_play(world, player, arg, admin),
        "cinematic_stop" => cinematic_stop(world, player, arg, admin),
        "cinematic_gesture" => cinematic_gesture(world),
        _ => return false,
    }
    true
}

/// port: ConVar.Player.cinematic_play
#[crate::probe::hit]
fn cinematic_play(world: &mut World, player: Entity, arg: &Arg, admin: bool) {
    if arg.full.is_empty() {
        return;
    }
    let what = if admin { arg.full.as_str() } else { arg.args.get(0) };
    relay(world, player, &format!("{} {what}", arg.name), admin);
}

/// port: ConVar.Player.cinematic_stop — an admin's line keeps the (empty) argument's space.
#[crate::probe::hit]
fn cinematic_stop(world: &mut World, player: Entity, arg: &Arg, admin: bool) {
    let line = if admin { format!("{} {}", arg.name, arg.full) } else { arg.name.clone() };
    relay(world, player, &line, admin);
}

/// port: ConVar.Player.cinematic_gesture — nothing unless `server.cinematic`.
/// TODO(exact): with it, `UpdateActiveItem(default)` and `Signal.Gesture` of the named player.
#[crate::probe::hit]
fn cinematic_gesture(world: &World) {
    if convars::flag(world, "server.cinematic", false) {
        tracing::warn!("cinematic_gesture under server.cinematic is not ported");
    }
}

/// `line` + the caller's `UserIDString`: to every client under `server.cinematic`, else to an admin caller.
fn relay(world: &mut World, player: Entity, line: &str, admin: bool) {
    let Some(id) = world.get::<Player>(player).map(|p| p.userid) else { return };
    let line = format!("{line} {id}");
    if convars::flag(world, "server.cinematic", false) {
        super::chat::broadcast_to_all_clients(world, &line, &[]);
    } else if admin {
        crate::entity::rpc::send_line(world, player, &line);
    }
}
