//! BasePlayer's static lookups, client-info reads, console echo and respawn/suicide gates
//! (breadth pass, unwired).

use bevy_ecs::prelude::*;

use super::player::Player;
use super::player_flags::{is_admin, is_developer};

/// port: BasePlayer.FindSleeping(ulong) — `sleepingPlayerLookup[userID]`.
#[crate::probe::hit]
pub fn find_sleeping(world: &mut World, user_id: u64) -> Option<Entity> {
    crate::admin::sleeping_players(world).into_iter().find(|&e| world.get::<Player>(e).is_some_and(|p| p.userid == user_id))
}

/// port: BasePlayer.FindAwakeOrSleepingByID
#[crate::probe::hit]
pub fn find_awake_or_sleeping_by_id(world: &mut World, user_id: u64) -> Option<Entity> {
    if user_id == 0 {
        return None;
    }
    crate::admin::find_by_id(world, user_id).or_else(|| find_sleeping(world, user_id))
}

/// `BasePlayer.bots`: players whose ServerInit saw `IsBot`.
// TODO(exact): vanilla's ListHashSet keeps ServerInit order; this is entity order.
fn bots(world: &mut World) -> Vec<Entity> {
    world.query::<(Entity, &Player)>().iter(world).filter(|(_, p)| p.userid < 10_000_000).map(|(e, _)| e).collect()
}

/// port: BasePlayer.FindBot
#[crate::probe::hit]
pub fn find_bot(world: &mut World, user_id: u64) -> Option<Entity> {
    for bot in bots(world) {
        if world.get::<Player>(bot).is_some_and(|p| p.userid == user_id) {
            return Some(bot);
        }
    }
    find_bot_closest_match(world, &user_id.to_string())
}

/// port: BasePlayer.FindBotClosestMatch — the first bot whose display name contains `name`.
#[crate::probe::hit]
pub fn find_bot_closest_match(world: &mut World, name: &str) -> Option<Entity> {
    if name.is_empty() {
        return None;
    }
    bots(world).into_iter().find(|&b| world.get::<Player>(b).is_some_and(|p| p.name.contains(name)))
}

fn info<'a>(world: &'a World, player: Entity, key: &str) -> Option<&'a str> {
    let conn = world.get::<Player>(player)?.owner?;
    crate::conn::connection(world, conn)?.info.get(key).map(String::as_str)
}

/// port: BasePlayer.GetInfoInt — `int.TryParse`, else the default.
#[crate::probe::hit]
pub fn get_info_int(world: &World, player: Entity, key: &str, default_val: i32) -> i32 {
    // TODO(exact): int.TryParse also accepts leading/trailing whitespace and a leading '+'.
    info(world, player, key).and_then(|v| v.parse().ok()).unwrap_or(default_val)
}

/// port: BasePlayer.GetInfoBool — `bool.TryParse` ("true"/"false", any case, trimmed), else the default.
#[crate::probe::hit]
pub fn get_info_bool(world: &World, player: Entity, key: &str, default_val: bool) -> bool {
    match info(world, player, key).map(|v| v.trim().to_ascii_lowercase()) {
        Some(v) if v == "true" => true,
        Some(v) if v == "false" => false,
        _ => default_val,
    }
}

/// port: BasePlayer.ConsoleMessage — `echo <msg>` to the player.
#[crate::probe::hit]
pub fn console_message(world: &mut World, player: Entity, msg: &str) {
    super::rpc::send_console_command(world, player, &format!("echo {msg}"), &[]);
}

// TODO(exact): vanilla's nextSuicideTime/nextRespawnTime are realtimeSinceStartup; CombatState's
// (combat::commands::kill, base::respawn) are sim seconds.
fn now(world: &World) -> f32 {
    world.resource::<crate::sim::SimTime>().seconds()
}

fn combat(world: &World, player: Entity) -> Option<&crate::combat::state::CombatState> {
    world.get::<crate::combat::state::CombatState>(player)
}

/// port: BasePlayer.CanSuicide
#[crate::probe::hit]
pub fn can_suicide(world: &World, player: Entity) -> bool {
    if is_admin(world, player) || is_developer(world, player) {
        return true;
    }
    now(world) > combat(world, player).map_or(0.0, |s| s.next_suicide)
}

/// port: BasePlayer.MarkSuicide
#[crate::probe::hit]
pub fn mark_suicide(world: &mut World, player: Entity) {
    let t = now(world) + 60.0;
    crate::combat::state::state(world, player).next_suicide = t;
}

/// port: BasePlayer.CanRespawn
#[crate::probe::hit]
pub fn can_respawn(world: &World, player: Entity) -> bool {
    now(world) > combat(world, player).map_or(0.0, |s| s.next_respawn)
}

/// port: BasePlayer.MarkRespawn
#[crate::probe::hit]
pub fn mark_respawn(world: &mut World, player: Entity, next_spawn_delay: f32) {
    let t = now(world) + next_spawn_delay;
    crate::combat::state::state(world, player).next_respawn = t;
}

/// port: BasePlayer.EndLooting
#[crate::probe::hit]
pub fn end_looting(world: &mut World, player: Entity) {
    crate::loot::panel::clear(world, player);
}
