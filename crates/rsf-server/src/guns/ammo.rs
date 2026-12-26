//! The player's inventory as an `IAmmoContainer` (PlayerInventory.FindAmmo / FindItemsByItemID /
//! HasAmmo / GiveItem) and `Item.UseItem` on ammo stacks.

use bevy_ecs::prelude::*;

use crate::entity::inventory::PlayerInventory;
use crate::gather::give::{GiveReason, create, give_item, place};
use crate::item::Item;
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::truth::ItemDefinitions;

fn is_ammo(defs: &ItemDefinitions, item: &Item, types: i32) -> bool {
    defs.get(item.itemid)
        .and_then(|d| d.ammo.as_deref())
        .is_some_and(|a| a.is_ammo(types))
}

/// port: PlayerInventory.FindItemsByItemID — main, belt, wear; item uids in list order.
#[crate::probe::hit]
pub fn find_items_by_itemid(world: &World, player: Entity, itemid: i32) -> Vec<u64> {
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return Vec::new();
    };
    [MAIN, BELT, WEAR]
        .iter()
        .flat_map(|&k| inv.containers.0[k].items.iter())
        .filter(|i| i.itemid == itemid)
        .map(|i| i.uid)
        .collect()
}

/// port: PlayerInventory.FindAmmo(AmmoTypes) — the first ammo item of `types`, main then belt.
#[crate::probe::hit]
pub fn find_ammo(world: &World, player: Entity, types: i32) -> Option<i32> {
    let inv = world.get::<PlayerInventory>(player)?;
    let defs = world.resource::<ItemDefinitions>();
    [MAIN, BELT]
        .iter()
        .flat_map(|&k| inv.containers.0[k].items.iter())
        .find(|i| is_ammo(defs, i, types))
        .map(|i| i.itemid)
}

/// port: PlayerInventory.HasAmmo
#[crate::probe::hit]
pub fn has_ammo(world: &World, player: Entity, types: i32) -> bool {
    find_ammo(world, player, types).is_some()
}

/// port: BaseProjectile.GetAvailableAmmo — the magazine's ammo type among `FindAmmo(list)`.
#[crate::probe::hit]
pub fn available_ammo(world: &World, player: Entity, types: i32, ammo_type: i32) -> i32 {
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return 0;
    };
    let defs = world.resource::<ItemDefinitions>();
    [MAIN, BELT]
        .iter()
        .flat_map(|&k| inv.containers.0[k].items.iter())
        .filter(|i| is_ammo(defs, i, types) && i.itemid == ammo_type)
        .map(|i| i.amount)
        .sum()
}

/// The amount of the item `uid`.
pub fn amount_of(world: &World, player: Entity, uid: u64) -> i32 {
    world
        .get::<PlayerInventory>(player)
        .and_then(|i| i.containers.item(uid))
        .map_or(0, |i| i.amount)
}

pub use crate::building::pay::use_items as use_item;

/// port: PlayerInventory.GiveItem(Item,ItemContainer,GiveItemOptions) (ItemManager.CreateByItemID(itemid, amount)) — no toast; a
/// refused item is lost, as vanilla's.
#[crate::probe::hit]
pub fn give_to_inventory(world: &mut World, player: Entity, itemid: i32, amount: i32) {
    if let Some(item) = create(world, itemid, amount) {
        let _ = place(world, player, item, |c, defs, item| {
            c.give(defs, item, None)
        });
    }
}

/// port: BasePlayer.GiveItem(Item,GiveItemReason,GiveItemOptions) (ItemManager.CreateByItemID(itemid, amount)) — with `note.inv`.
#[crate::probe::hit]
pub fn give_to_player(world: &mut World, player: Entity, itemid: i32, amount: i32) {
    if let Some(item) = create(world, itemid, amount) {
        give_item(world, player, item, GiveReason::Generic);
    }
}
