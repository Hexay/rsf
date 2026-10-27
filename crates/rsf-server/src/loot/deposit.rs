//! MoveItem from the player into the open loot container (`PlayerInventory.MoveItem` with a
//! `loot.FindContainer` target).

use bevy_ecs::prelude::*;

use super::LootInventory;
use super::panel::{Looting, clear, mark_dirty};
use crate::entity::NetIds;
use crate::entity::bounds::{distance, eyes_position};
use crate::entity::held_parent::on_left_player;
use crate::entity::inventory::PlayerInventory;
use crate::item::Item;
use crate::truth::ItemDefinitions;

/// The open loot container if its uid is `container`.
pub fn looted_container(world: &World, player: Entity, container: u64) -> Option<Entity> {
    let src = world.get::<Looting>(player)?.source?;
    let inv = world.get::<LootInventory>(src)?;
    (inv.0.uid == container).then_some(src)
}

/// The open loot panel's source, if it has a container.
pub fn open_loot(world: &World, player: Entity) -> Option<Entity> {
    let src = world.get::<Looting>(player)?.source?;
    world.get::<LootInventory>(src).is_some().then_some(src)
}

/// port: Item.MoveToContainer into the looted container — `amount` of the player's item `uid`
/// (split off when partial) onto a stack of the same item with room, else into `slot` (or the
/// first free one). An item the container refuses stays with the player. Not yet: swapping with
/// a different item in `slot`, `maxStackSize` splits, the container's item filters.
pub fn move_to_loot(world: &mut World, player: Entity, src: Entity, uid: u64, slot: i32, amount: i32) {
    if crate::base::storage::deposit(world, player, src, uid, slot, amount) {
        return;
    }
    if world.get_entity(src).is_err() || distance(world, src, eyes_position(world, player)) > 3.0 {
        clear(world, player);
        return;
    }
    let Some(item) = world
        .get::<PlayerInventory>(player)
        .and_then(|inv| inv.containers.item(uid))
        .cloned()
    else {
        return;
    };
    let Some(LootInventory(target)) = world.get::<LootInventory>(src).cloned() else {
        return;
    };
    if target.is_locked() || !target.can_accept_item(world.resource::<ItemDefinitions>(), &item, slot) {
        return;
    }
    let mut part = item.clone();
    part.amount = amount.min(item.amount);
    if part.amount < item.amount {
        part.uid = world.resource_mut::<NetIds>().take().0;
        part.held_entity = 0;
    }
    let stack = target
        .items
        .iter()
        .position(|s| s.itemid == part.itemid && part.stackable > 1 && s.amount < target.max_stackable(s));
    let mut loot = target;
    let placed = match stack {
        Some(i) => {
            let n = (loot.max_stackable(&loot.items[i]) - loot.items[i].amount).min(part.amount);
            loot.items[i].amount += n;
            loot.dirty = true;
            n
        }
        None => {
            let n = part.amount;
            part.position = slot;
            match loot.insert(part.clone()) {
                Ok(()) => n,
                Err(_) => 0,
            }
        }
    };
    if placed == 0 {
        return;
    }
    take_from_player(world, player, uid, placed);
    if let Some(i) = loot.find(uid) {
        on_left_player(world, &mut loot.items[i]);
    }
    world.entity_mut(src).insert(LootInventory(loot));
    mark_dirty(world, player);
}

/// The placed amount leaves the player's stack.
fn take_from_player(world: &mut World, player: Entity, uid: u64, n: i32) {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
        return;
    };
    let Some((c, i)) = inv.containers.find(uid) else {
        return;
    };
    let left = inv.containers.0[c].items[i].amount - n;
    if left <= 0 {
        let _: Option<Item> = inv.containers.0[c].remove(uid);
    } else {
        inv.containers.0[c].items[i].amount = left;
        inv.containers.0[c].dirty = true;
    }
}
