//! `ItemModEntity.OnParentChanged` for items entering, leaving or moving within a player's
//! inventory: a `playerOnlyEntity` item (planners, deployables) has a held entity only while a
//! player holds it — killed when it leaves a container, created again when it lands in one.

use bevy_ecs::prelude::*;

use super::held::{clear_owner_player, set_owner_player, spawn};
use super::inventory::PlayerInventory;
use super::{NetId, NetIndex, kill};
use crate::item::Item;
use crate::truth::ItemDefinitions;

fn player_only(world: &World, itemid: i32) -> bool {
    world
        .resource::<ItemDefinitions>()
        .get(itemid)
        .is_some_and(|d| d.player_only_entity)
}

/// port: ItemModEntity.OnParentChanged with the player as owner — a player-only item without a
/// held entity creates one (`CreateEntity`); then `ParentToPlayer` → SetOwnerPlayer.
#[crate::probe::hit]
pub fn on_given_to_player(world: &mut World, player: Entity, item_uid: u64) {
    let Some((itemid, held)) = world
        .get::<PlayerInventory>(player)
        .and_then(|inv| inv.containers.item(item_uid))
        .map(|i| (i.itemid, i.held_entity))
    else {
        return;
    };
    let mut held = held;
    if held == 0 && player_only(world, itemid) {
        let Some(prefab) = world.resource::<ItemDefinitions>().get(itemid).and_then(|d| d.held_entity) else {
            return;
        };
        super::holster::watch_added(world, player);
        held = spawn(world, prefab, item_uid).0;
        if let Some(mut inv) = world.get_mut::<PlayerInventory>(player)
            && let Some((c, i)) = inv.containers.find(item_uid)
        {
            inv.containers.0[c].items[i].held_entity = held;
        }
    }
    if held != 0 {
        set_owner_player(world, NetId(held), player);
    }
    if let Some(item) = world
        .get::<PlayerInventory>(player)
        .and_then(|inv| inv.containers.item(item_uid))
        .cloned()
    {
        super::associated::update_parent(world, &item, Some(player));
        crate::persist::held_saving::set_parent(world, &item, Some(player));
    }
}

/// port: Item.SplitItem's new item into the player's inventory — `ItemManager.Create`
/// (ItemModEntity.OnItemCreated: a held entity unless `playerOnlyEntity`), then
/// `MoveToContainer` (OnParentChanged, which creates a player-only one).
#[crate::probe::hit]
pub fn on_split_to_player(world: &mut World, player: Entity, item_uid: u64) {
    let def = world
        .get::<PlayerInventory>(player)
        .and_then(|inv| inv.containers.item(item_uid))
        .filter(|i| i.held_entity == 0)
        .and_then(|i| world.resource::<ItemDefinitions>().get(i.itemid))
        .filter(|d| !d.player_only_entity)
        .and_then(|d| d.held_entity);
    if let Some(prefab) = def {
        let held = spawn(world, prefab, item_uid).0;
        if let Some(mut inv) = world.get_mut::<PlayerInventory>(player)
            && let Some((c, i)) = inv.containers.find(item_uid)
        {
            inv.containers.0[c].items[i].held_entity = held;
        }
    }
    on_given_to_player(world, player, item_uid);
}

/// port: ItemModEntity.OnParentChanged without an owner (`RemoveFromContainer`) — a
/// player-only item's held entity is killed, any other is unparented (ClearOwnerPlayer); then
/// the associated entity's `UpdateParent` (later in `itemMods`).
#[crate::probe::hit]
pub fn on_left_player(world: &mut World, item: &mut Item) {
    release_held(world, item);
    super::associated::update_parent(world, item, None);
}

/// `on_left_player`'s ItemModEntity half.
pub fn release_held(world: &mut World, item: &mut Item) {
    let id = NetId(item.held_entity);
    if id.0 != 0 && player_only(world, item.itemid) {
        if let Some(&e) = world.resource::<NetIndex>().0.get(&id) {
            kill::kill(world, e);
        }
        item.held_entity = 0;
    } else if id.0 != 0 {
        clear_owner_player(world, id);
    }
}

/// port: Item.MoveToContainer from the player into a loot container — `on_left_player`, then
/// `SetParent(container)`'s OnParentChanged: the associated entity follows the item to the
/// container's `entityOwner` (`box`; `None` for a container nested in an item).
#[crate::probe::hit]
pub fn on_entered_loot(world: &mut World, item: &mut Item, owner: Option<Entity>) {
    on_left_player(world, item);
    if owner.is_some() {
        super::associated::update_parent(world, item, owner);
    }
    crate::persist::held_saving::set_parent(world, item, owner);
}

/// port: Item.MoveToContainer across the player's containers — `RemoveFromContainer` then
/// `SetParent(newcontainer)`: OnParentChanged without, then with the owner.
#[crate::probe::hit]
pub fn moved_within_player(world: &mut World, player: Entity, item_uid: u64) {
    left_container(world, player, item_uid);
    on_given_to_player(world, player, item_uid);
}

/// `Item.MoveToContainer`'s swap: the moved item (`items`' last) leaves first, then the
/// displaced one; that one lands first.
pub fn swapped_within_player(world: &mut World, player: Entity, items: &[u64]) {
    items.iter().rev().for_each(|&i| left_container(world, player, i));
    items.iter().for_each(|&i| on_given_to_player(world, player, i));
}

fn left_container(world: &mut World, player: Entity, item_uid: u64) {
    let Some(mut item) = world
        .get::<PlayerInventory>(player)
        .and_then(|inv| inv.containers.item(item_uid))
        .cloned()
    else {
        return;
    };
    on_left_player(world, &mut item);
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player)
        && let Some((c, i)) = inv.containers.find(item_uid)
    {
        inv.containers.0[c].items[i].held_entity = item.held_entity;
    }
}
