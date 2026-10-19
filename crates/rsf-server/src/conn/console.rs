//! Client console commands (`ConsoleNetwork.OnClientCommand`): the few M2 runs —
//! `global.teleportpos` (admin, `ServerVar`) and `inventory.endloot` (`ServerUserVar`). Others are
//! ignored, as are commands from a connection without a player.

use bevy_ecs::prelude::*;
use rsf_net::{ConsoleCommandC2S, Payload};

use super::connection;
use crate::entity::groups::SubscriberIndex;
use crate::entity::player::{Player, life};
use crate::math::Vec3;
use crate::net::ConnId;

/// port: ConsoleNetwork.OnClientCommand — a malformed packet is ignored.
pub fn on_client_command(world: &mut World, conn: ConnId, data: &[u8]) {
    let Ok(ConsoleCommandC2S(line)) = ConsoleCommandC2S::decode(data) else {
        return;
    };
    let Some(&player) = world.resource::<SubscriberIndex>().0.get(&conn) else {
        return;
    };
    let line = line.trim();
    let (cmd, args) = line.split_once(' ').unwrap_or((line, ""));
    let admin = connection(world, conn).is_some_and(|c| c.auth_level > 0);
    if let Some(sub) = cmd.strip_prefix("craft.")
        && crate::craft::console::run(world, conn, player, sub, args)
    {
        return;
    }
    match cmd
        .trim_start_matches("global.")
        .trim_start_matches("inventory.")
    {
        "teleportpos" if admin => teleportpos(world, player, args),
        "endloot" => end_loot(world, player),
        _ => tracing::debug!("{conn:?} console: {cmd} not handled"),
    }
}

/// port: ConVar.Global.teleportpos — `x,y,z` (quotes and ", " allowed) for an alive caller.
fn teleportpos(world: &mut World, player: Entity, args: &str) {
    let alive = world
        .get::<Player>(player)
        .is_some_and(|p| p.lifestate == life::ALIVE);
    let s = args.replace(", ", ",");
    let v: Vec<f32> = s
        .trim()
        .trim_matches('"')
        .split(',')
        .filter_map(|t| t.trim().parse().ok())
        .collect();
    if let (true, [x, y, z]) = (alive, v.as_slice()) {
        crate::entity::antihack::teleport(world, player, Vec3::new(*x, *y, *z));
    }
}

/// port: ConVar.Inventory.endloot — not dead or sleeping: `loot.Clear()`.
fn end_loot(world: &mut World, player: Entity) {
    let ok = world.get::<Player>(player).is_some_and(|p| {
        p.lifestate == life::ALIVE && !p.has(crate::entity::player::flags::SLEEPING)
    });
    if ok {
        crate::loot::panel::clear(world, player);
    }
}
