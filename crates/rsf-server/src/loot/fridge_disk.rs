//! RespawnableLootFridge's save record (`lootContainer`: the countdown's rest and the refresh
//! cycle) and its load.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, LootContainer as ProtoLootContainer};

use super::fridge::{block_item_input, settings, start_countdown, state, update};
use super::refresh::running;
use crate::entity::save::SaveInfo;

/// port: RespawnableLootFridge.Load (fromDisk) — the saved cycle and countdown, else
/// (`initialLootSpawn`) a fresh countdown.
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, disk: &ProtoEntity) {
    let Some(s) = settings(world, e).filter(|_| state(world, e).refreshes()) else { return };
    match disk.loot_container.as_deref() {
        Some(lc) => {
            let (r, o, left) = (lc.refreshes_until_full_spawn, lc.opened_since_full_spawn, lc.countdown_time_remaining);
            update(world, e, |f| (f.refreshes_until_full, f.opened_since_full) = (r, o));
            start_countdown(world, e, Some(left));
        }
        None if s.initial && !super::fridge::live_save(world) => {
            update(world, e, |f| f.refreshes_until_full = s.interval());
            start_countdown(world, e, None);
        }
        None => {}
    }
}

/// port: RespawnableLootFridge.Save (forDisk) — while its countdown runs.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if settings(world, e).is_none() {
        return;
    }
    let f = state(world, e);
    msg.loot_container = running(world, e).map(|c| {
        Box::new(ProtoLootContainer {
            countdown_time_remaining: c.left(info.game_time(world)),
            refreshes_until_full_spawn: f.refreshes_until_full,
            opened_since_full_spawn: f.opened_since_full,
        })
    });
}

pub fn post_server_load_all(world: &mut World) {
    let es: Vec<Entity> = world.query_filtered::<Entity, With<super::fridge::Fridge>>().iter(world).collect();
    for e in es {
        post_server_load(world, e);
    }
}

/// port: RespawnableLootFridge.PostServerLoad — `blockPlayerItemInput`: NoItemInput.
#[crate::probe::hit]
pub fn post_server_load(world: &mut World, e: Entity) {
    if settings(world, e).is_some_and(|s| s.block_input) {
        block_item_input(world, e);
    }
}
