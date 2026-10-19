//! `BasePlayer.GiveItem`: into the inventory (`PlayerInventory.GiveItem`), the client's
//! `note.inv` toast, or dropped at the eyes when nothing takes it.

use bevy_ecs::prelude::*;

use crate::entity::bounds::eyes_position;
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc::command;
use crate::entity::{NetId, NetIds, NetIndex, held, kill, world_item};
use crate::item::Item;
use crate::truth::ItemDefinitions;

/// `BaseEntity.GiveItemReason`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GiveReason {
    Generic = 0,
    ResourceHarvested = 1,
    PickedUp = 2,
}

/// `ItemManager.CreateByItemID(itemid, amount)` — a fresh uid, then the held entity of a
/// holdable item (a collectible's seed; ItemModEntity.OnItemCreated).
pub fn create(world: &mut World, itemid: i32, amount: i32) -> Option<Item> {
    let def = world.resource::<ItemDefinitions>().get(itemid)?.clone();
    let uid = world.resource_mut::<NetIds>().take().0;
    let mut item = Item::new(uid, &def, amount, 0);
    if let Some(prefab) = def.held_entity {
        item.held_entity = held::spawn(world, prefab, uid).0;
    }
    Some(item)
}

/// The stacks `item` must be split into before `GiveItem` (`while amount > MaxStackable`).
pub fn give_split(world: &mut World, player: Entity, mut item: Item, reason: GiveReason) {
    while item.stackable > 0 && item.amount > item.stackable {
        let n = item.stackable;
        item.amount -= n;
        let Some(part) = create(world, item.itemid, n) else {
            break;
        };
        give_item(world, player, part, reason);
    }
    give_item(world, player, item, reason);
}

/// port: BasePlayer.GiveItem(Item,GiveItemReason,GiveItemOptions) — `note.inv itemid amount name
/// reason` on success (no custom item names: name ""), its held entity to the player
/// (ItemModEntity.OnParentChanged), else `Item.Drop` at the eyes. No stats or missions yet.
pub fn give_item(world: &mut World, player: Entity, item: Item, reason: GiveReason) {
    let (uid, itemid, amount, held_id) = (item.uid, item.itemid, item.amount, item.held_entity);
    let rest = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(player)?;
        inv.containers.give(&defs, item, None).err()
    });
    if rest.is_none() && held_id != 0 {
        let kept = world
            .get::<PlayerInventory>(player)
            .is_some_and(|inv| inv.containers.item(uid).is_some());
        match world.resource::<NetIndex>().0.get(&NetId(held_id)).copied() {
            // Stacked onto an existing item: Item.Remove → ItemModEntity.OnRemove kills it.
            Some(e) if !kept => kill::kill(world, e),
            _ => held::set_owner_player(world, NetId(held_id), player),
        }
    }
    match rest {
        None => command(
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
        Some(item) => {
            let at = eyes_position(world, player).into();
            world_item::drop(world, item, at);
        }
    }
}
