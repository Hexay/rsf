//! `BasePlayer.GiveItem`: into the inventory (`PlayerInventory.GiveItem`), the client's
//! `note.inv` toast, or dropped at the eyes when nothing takes it.

use bevy_ecs::prelude::*;
use rsf_plugins::HookItem;

use crate::entity::bounds::eyes_position;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player_missions as pm;
use crate::entity::rpc::command;
use crate::entity::{NetId, NetIndex, kill, world_item};
use crate::item::Item;
pub use crate::item::give::GiveOptions;
use crate::item::moves::{Containers, WEAR};
use crate::truth::ItemDefinitions;

/// `BaseEntity.GiveItemReason`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GiveReason {
    Generic = 0,
    ResourceHarvested = 1,
    PickedUp = 2,
    Crafted = 3,
}

pub use crate::item_create::create;

/// `item` through plugin hooks that may change it in place (dispenser, pickup): `None` when
/// the hook returned non-null (`hook` → true) or left no amount (vanilla would give an empty stack).
pub fn through_hook(world: &mut World, item: Item, hook: impl FnOnce(&mut World, &mut HookItem) -> bool) -> Option<Item> {
    let before = HookItem { item_id: item.itemid, amount: item.amount, skin: item.skin };
    let mut after = before;
    if hook(world, &mut after) {
        return None;
    }
    if after == before {
        return Some(item);
    }
    let mut item = if after.item_id == item.itemid { item } else { create(world, after.item_id, after.amount)? };
    item.amount = after.amount;
    item.skin = after.skin;
    (item.amount > 0).then_some(item)
}

/// The stacks `item` must be split into before `GiveItem` (`while amount > MaxStackable`).
pub fn give_split(world: &mut World, player: Entity, mut item: Item, reason: GiveReason, options: GiveOptions) {
    while item.stackable > 0 && item.amount > item.stackable {
        let n = item.stackable;
        item.amount -= n;
        let Some(part) = create(world, item.itemid, n) else {
            break;
        };
        give(world, player, part, reason, options, false);
    }
    give(world, player, item, reason, options, false);
}

/// port: BasePlayer.GiveItem(Item,GiveItemReason,GiveItemOptions) — `note.inv itemid amount name
/// reason` on success (no custom item names: name ""), its held entity to the player
/// (ItemModEntity.OnParentChanged), else `Item.Drop` at the eyes. A harvest counts
/// `harvest.<shortname>` (life stat; no Steam/server stats yet), and with a catch towards the missions.
#[crate::probe::hit]
pub fn give_item(world: &mut World, player: Entity, item: Item, reason: GiveReason) {
    give(world, player, item, reason, GiveOptions::None, false);
}

/// [`give_item`] with `GiveItemOptions.BackpackOverflow`.
pub fn give_overflowing(world: &mut World, player: Entity, item: Item, reason: GiveReason) {
    give(world, player, item, reason, GiveOptions::BackpackOverflow, false);
}

/// [`give_overflowing`] of a picked-up world item: still `IsDroppedInWorld` (WorldItem.Pickup gives
/// it before the entity dies), so an `equipOnPickup` wearable goes to the wear container.
pub fn give_world_item(world: &mut World, player: Entity, item: Item) {
    give(world, player, item, GiveReason::PickedUp, GiveOptions::BackpackOverflow, true);
}

fn give(world: &mut World, player: Entity, item: Item, reason: GiveReason, options: GiveOptions, dropped: bool) {
    let (itemid, amount) = (item.itemid, item.amount);
    if matches!(reason, GiveReason::ResourceHarvested) {
        let short = world.resource::<ItemDefinitions>().get(itemid).map(|d| d.shortname.clone());
        if let Some(short) = short {
            crate::entity::life_story::add_life_stat(world, player, &format!("harvest.{short}"), amount);
        }
    }
    if matches!(reason, GiveReason::ResourceHarvested | GiveReason::Crafted) {
        pm::process_mission_event_int(world, player, pm::event::HARVEST, itemid, amount as f32); // as-ok: C# (float)int
    }
    match inventory_give(world, player, item, options, dropped) {
        Ok(()) => command(
            world,
            player,
            "note.inv",
            &[
                itemid.to_string(),
                amount.to_string(),
                String::new(),
                (reason as i32).to_string(),
            ],
        ),
        Err(item) => {
            let at = eyes_position(world, player).into();
            let v = crate::item_physics::velocity::player_drop(world, player);
            world_item::drop_moving(world, item, at, v);
        }
    }
}

/// `player.inventory.GiveItem(item, options)`: no notice; a refused item comes back.
pub fn inventory_give(world: &mut World, player: Entity, item: Item, options: GiveOptions, dropped: bool) -> Result<(), Item> {
    let mut gate = crate::plugins::item_hooks::settle_accept(world, Some(player), |w, gate| {
        if let Some(inv) = w.get::<PlayerInventory>(player) {
            _ = inv.containers.clone().give_gated(w.resource::<ItemDefinitions>(), item.clone(), None, dropped, options, gate);
        }
    });
    place(world, player, item, |c, defs, item| c.give_gated(defs, item, None, dropped, options, &mut gate))
}

/// An item into the player's containers by `how` (e.g. `PlayerInventory.GiveItem`), with its held
/// entity: created if player-only and owned by the player once placed (`OnParentChanged`), killed
/// when it merged into an existing stack (`Item.Remove` → ItemModEntity.OnRemove). The refused
/// item comes back.
pub fn place(
    world: &mut World,
    player: Entity,
    item: Item,
    how: impl FnOnce(&mut Containers, &ItemDefinitions, Item) -> Result<(), Item>,
) -> Result<(), Item> {
    let (uid, held_id) = (item.uid, item.held_entity);
    world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        match world.get_mut::<PlayerInventory>(player) {
            Some(mut inv) => how(&mut inv.containers, &defs, item),
            None => Err(item),
        }
    })?;
    crate::missions::acquire::on_items_added(world);
    let kept = world
        .get::<PlayerInventory>(player)
        .is_some_and(|inv| crate::loot::nested::item(&inv.containers, uid).is_some());
    if kept {
        crate::entity::held_parent::on_given_to_player(world, player, uid);
        // containerWear's onItemAddedRemoved, onItemContentsChanged
        if world.get::<PlayerInventory>(player).is_some_and(|inv| crate::loot::nested::holds(&inv.containers.0[WEAR], uid)) {
            crate::entity::player_inv_events::on_clothing_changed(world, player);
        }
    } else if let Some(e) = world.resource::<NetIndex>().0.get(&NetId(held_id)).copied() {
        kill::kill(world, e);
    }
    Ok(())
}
