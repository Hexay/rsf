//! `BasePlayer.PersistantPlayerInfo` and `PlayerBlueprints`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::PersistantPlayer;

use crate::deployable::ctx::{self, Args};
use crate::entity::life_story::add_life_stat;
use crate::persist::Persist;
use crate::truth::ItemDefinitions;
use crate::truth::blueprints::Blueprints;

const UNLOCKED: &str = "UnlockedBlueprint";

/// `cachedPersistantPlayer`, as `BasePlayer.Save` reads it.
pub fn cached(world: &World, player: Entity) -> Option<&PersistantPlayer> {
    world.get_resource::<Persist>()?.blueprints.cached.get(&player)
}

/// PlayerInit's `cachedPersistantPlayer = GetPlayerInfo(userID)`.
pub fn load(world: &mut World, player: Entity) {
    let userid = ctx::userid(world, player);
    if let Some(mut p) = world.get_resource_mut::<Persist>() {
        let info = p.blueprints.db.as_ref().map(|db| db.player_info(userid)).unwrap_or_default();
        p.blueprints.cached.insert(player, info);
    }
}

/// A destroyed player's cache or research table's fields.
pub fn forget(world: &mut World, e: Entity) {
    if let Some(mut p) = world.get_resource_mut::<Persist>() {
        p.blueprints.cached.remove(&e);
        p.blueprints.benches.remove(&e);
    }
}

/// port: BasePlayer.get_PersistantPlayerInfo
#[crate::probe::hit]
pub fn info(world: &mut World, player: Entity) -> PersistantPlayer {
    if cached(world, player).is_none() {
        load(world, player);
    }
    cached(world, player).cloned().unwrap_or_default()
}

/// port: BasePlayer.set_PersistantPlayerInfo — cached, and written to the file at once.
#[crate::probe::hit]
fn set_info(world: &mut World, player: Entity, info: PersistantPlayer) {
    let (userid, now) = (ctx::userid(world, player), crate::persist::epoch_now(world));
    let Some(mut p) = world.get_resource_mut::<Persist>() else { return };
    if let Some(Err(e)) = p.blueprints.db.as_ref().map(|db| db.set(userid, &info, now.cast_signed())) {
        tracing::error!("player blueprints of {userid} not written: {e}");
    }
    p.blueprints.cached.insert(player, info);
}

fn add_missing(info: &mut PersistantPlayer, items: &[i32]) {
    for id in items {
        if !info.unlocked_items.contains(id) {
            info.unlocked_items.push(*id);
        }
    }
}

/// port: PlayerBlueprints.Reset
#[crate::probe::hit]
pub fn reset(world: &mut World, player: Entity) {
    let mut p = info(world, player);
    p.unlocked_items.clear();
    set_info(world, player, p);
    ctx::update(world, player);
}

/// port: PlayerBlueprints.UnlockAll — in `ItemManager.bpList` order.
#[crate::probe::hit]
pub fn unlock_all(world: &mut World, player: Entity) {
    let bps = world.resource::<Blueprints>();
    let own = |id| bps.learn(id).is_some_and(|l| l.default_blueprint);
    let ids: Vec<i32> = bps.bp_list().filter(|b| b.user_craftable && !own(b.itemid)).map(|b| b.itemid).collect();
    let mut p = info(world, player);
    add_missing(&mut p, &ids);
    set_info(world, player, p);
    ctx::update_now(world, player);
    ctx::rpc_player(world, player, player, UNLOCKED, Args::new().i32(0));
}

/// port: PlayerBlueprints.IsUnlocked
#[crate::probe::hit]
pub fn is_unlocked(world: &mut World, player: Entity, itemid: i32) -> bool {
    info(world, player).unlocked_items.contains(&itemid)
}

/// port: PlayerBlueprints.Unlock
#[crate::probe::hit]
pub fn unlock(world: &mut World, player: Entity, itemid: i32) {
    let mut p = info(world, player);
    if p.unlocked_items.contains(&itemid) {
        return;
    }
    p.unlocked_items.push(itemid);
    set_info(world, player, p);
    ctx::update_now(world, player);
    ctx::rpc_player(world, player, player, UNLOCKED, Args::new().i32(itemid));
    add_life_stat(world, player, "blueprint_studied", 1);
}

/// port: PlayerBlueprints.UnlockList — sent and counted in full, whatever of it was new.
#[crate::probe::hit]
pub fn unlock_list(world: &mut World, player: Entity, items: Vec<i32>) {
    let mut p = info(world, player);
    add_missing(&mut p, &items);
    set_info(world, player, p);
    ctx::update_now(world, player);
    ctx::rpc_player(world, player, player, UNLOCKED, Args::new());
    add_life_stat(world, player, "blueprint_studied", i32::try_from(items.len()).unwrap_or(i32::MAX));
}

/// port: PlayerBlueprints.HasUnlocked — `RequireUnlockedItem` first, then the default blueprints
/// and what the player learned. TODO(exact): the tutorial's block and force list, the Steam
/// inventory and DLC licences (`bypassLicenseCheck`): such an item counts as not owned.
#[crate::probe::hit]
pub fn has_unlocked(world: &mut World, player: Entity, itemid: i32) -> bool {
    let bps = world.resource::<Blueprints>();
    let default = bps.is_default(itemid);
    if let Some((required, steam)) = bps.get(itemid).map(|b| (b.require_unlocked_item, b.needs_steam_item)) {
        if required.is_some_and(|r| r != itemid && !has_unlocked(world, player, r)) {
            return false;
        }
        if steam || world.resource::<ItemDefinitions>().get(itemid).is_some_and(|d| d.steam_dlc) {
            return false;
        }
    }
    default || is_unlocked(world, player, itemid)
}
