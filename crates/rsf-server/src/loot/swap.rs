//! `Item.MoveToContainer`'s swap branch for a whole loot item dropped on an occupied player slot:
//! the occupant goes to the loot item's old slot.

use bevy_ecs::prelude::*;

use super::LootInventory;
use super::panel::mark_dirty;
use crate::entity::held_parent::{on_given_to_player, on_left_player};
use crate::entity::inventory::PlayerInventory;
use crate::truth::ItemDefinitions;

/// port: Item.MoveToContainer (swap) — `uid` (all of it) from `src`'s container into the player's
/// container `to` at `slot`. `false` when it is no swap (empty slot, a stackable match) and the
/// caller's stack/move path runs; `true` when the swap ran or `CanMoveTo` refused it.
pub fn from_loot(world: &mut World, player: Entity, src: Entity, uid: u64, to: usize, slot: i32) -> bool {
    let Some(item) = world.get::<LootInventory>(src).and_then(|c| c.0.find(uid).map(|i| c.0.items[i].clone())) else {
        return false;
    };
    let Some(occupant) = world.get::<PlayerInventory>(player).and_then(|inv| {
        let c = &inv.containers.0[to];
        c.slot(slot).map(|i| c.items[i].clone())
    }) else {
        return false;
    };
    if occupant.itemid == item.itemid && occupant.stackable > 1 {
        return false;
    }
    let oven = crate::base::oven::fields(world, src);
    let back_ok = match &oven {
        Some(f) => crate::base::oven::item_filter(world, f, &occupant, item.position, true),
        None => world.get::<LootInventory>(src).is_some_and(|c| {
            !c.0.is_locked() && c.0.can_accept_item(world.resource::<ItemDefinitions>(), &occupant, item.position)
        }),
    };
    let in_ok = world
        .get::<PlayerInventory>(player)
        .is_some_and(|inv| inv.containers.0[to].can_accept_item(world.resource::<ItemDefinitions>(), &item, slot));
    if !back_ok || !in_ok {
        return true;
    }
    let Some(mut moved) = world.get_mut::<LootInventory>(src).and_then(|mut c| c.0.remove(uid)) else {
        return true;
    };
    let Some(mut out) = world.get_mut::<PlayerInventory>(player).and_then(|mut inv| inv.containers.0[to].remove(occupant.uid)) else {
        return true;
    };
    crate::base::storage::taken_out(world, src, &mut moved, false);
    out.position = item.position;
    moved.position = slot;
    on_left_player(world, &mut out);
    let out_uid = out.uid;
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
        _ = inv.containers.0[to].insert(moved);
    }
    if let Some(mut c) = world.get_mut::<LootInventory>(src) {
        _ = c.0.insert(out);
        c.0.dirty = true;
    }
    if oven.is_some() {
        crate::base::cook::on_added(world, src, out_uid);
    }
    on_given_to_player(world, player, uid);
    mark_dirty(world, player);
    true
}
