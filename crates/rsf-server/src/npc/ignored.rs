//! `SimpleAIMemory.PlayerIgnoreList` (kept on the player: `Player::ai_ignored`) and its console commands.

use bevy_ecs::prelude::*;

use crate::console::Arg;
use crate::console::text::TextTable;
use crate::entity::player::Player;

/// `SimpleAIMemory.PlayerIgnoreList.Contains(player)`.
pub fn contains(world: &World, e: Entity) -> bool {
    world.get::<Player>(e).is_some_and(|p| p.ai_ignored)}

/// `AI.ignoreplayers`.
pub fn all_players(world: &World) -> bool {
    crate::conn::convars::flag(world, "ai.ignoreplayers", false)
}

fn set(world: &mut World, arg: &Arg, ignored: bool) -> String {
    let named = !arg.args.0.is_empty();
    let found = if named { crate::entity::ext_port::arg_player_or_sleeper(world, &arg.args, 0) } else { crate::events::convars_port::arg_player(world, arg) };
    let Some(e) = found.filter(|&e| crate::admin::conn_of(world, e).is_some()) else { return "Player not found.".into() };
    if let Some(mut p) = world.get_mut::<Player>(e) {
        p.ai_ignored = ignored;
    }
    String::new()
}

/// port: ConVar.AI.addignoreplayer
#[crate::probe::hit]
pub fn add(world: &mut World, arg: &Arg) -> String {
    set(world, arg, true)
}

/// port: ConVar.AI.removeignoreplayer
#[crate::probe::hit]
pub fn remove(world: &mut World, arg: &Arg) -> String {
    set(world, arg, false)
}

/// port: ConVar.AI.clearignoredplayers
#[crate::probe::hit]
pub fn clear(world: &mut World, _: &Arg) -> String {
    for mut p in world.query::<&mut Player>().iter_mut(world) {
        if p.ai_ignored {
            p.ai_ignored = false;
        }
    }
    String::new()
}

/// port: ConVar.AI.printignoredplayers
/// TODO(exact): the HashSet's order; by Steam ID here.
#[crate::probe::hit]
pub fn print(world: &mut World, _: &Arg) -> String {
    let mut all: Vec<(u64, String)> = world.query::<&Player>().iter(world).filter(|p| p.ai_ignored).map(|p| (p.userid, p.name.clone())).collect();
    all.sort_unstable();
    let mut table = TextTable::new(&["Name", "Steam ID"]);
    for (id, name) in all {
        table.add_row(vec![name, id.to_string()]);
    }
    table.to_string()
}
