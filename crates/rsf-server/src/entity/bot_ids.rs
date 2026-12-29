//! A bot's `userID` (every `BasePlayer` spawned without one, NPCs included): `BasePlayer.freeBotIds`, a stack, else
//! `botIdCounter` ([`BotIds`]).

use bevy_ecs::prelude::*;

use super::Networkable;
use super::player::Player;
use super::player_cleanup::{BotIds, reserve_bot_ids};
use super::saved::Restored;

const MAX_BOT_ID: u64 = 10_000_000;

/// SaveRestore.Load's `ReserveBotIds` over the loaded records' bot ids, before any of them spawns. `later`: net ids of a
/// replay's pinned NPCs vanilla had not spawned by the window's start.
/// TODO(exact): a window's `freeBotIds` order, vanilla's history of bots killed before it, is in no recording.
pub fn reserve_loaded(world: &mut World, later: &[u64]) {
    let mut records = world.query::<(&Networkable, Option<&Restored>, Option<&Player>)>();
    let mut used: Vec<u64> = records
        .iter(world)
        .filter(|(n, ..)| !later.contains(&n.id.0))
        .filter_map(|(_, r, p)| p.map(|p| p.userid).or_else(|| Some(r?.0.base_player.as_ref()?.userid)))
        .filter(|&u| u != 0 && u < MAX_BOT_ID)
        .collect();
    used.sort_unstable();
    used.dedup();
    reserve_bot_ids(world, &mut used);
}

/// port: BasePlayer.ServerInit's `userID` for a player spawned without one.
#[crate::probe::hit]
pub fn take(world: &mut World) -> u64 {
    if !world.contains_resource::<BotIds>() {
        reserve_loaded(world, &[]);
    }
    let mut ids = world.resource_mut::<BotIds>();
    if let Some(id) = ids.free_bot_ids.pop() {
        return id;
    }
    if ids.bot_id_counter < MAX_BOT_ID {
        ids.bot_id_counter += 1;
        return ids.bot_id_counter - 1;
    }
    crate::rand::range_int(world, "BasePlayer.ServerInit", 0, 10_000_000) as u64
}

/// BasePlayer.DoServerDestroy's `freeBotIds.Add(userID)` of a bot.
pub fn free(world: &mut World, e: Entity) {
    let player = world.get::<Player>(e).map(|p| p.userid);
    let id = player.or_else(|| Some(world.get::<Restored>(e).filter(|_| crate::npc::is(world, e))?.0.base_player.as_ref()?.userid));
    if let (Some(id), Some(mut ids)) = (id.filter(|&u| u != 0 && u < MAX_BOT_ID), world.get_resource_mut::<BotIds>()) {
        ids.free_bot_ids.push(id);
    }
}
