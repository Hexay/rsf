//! Taking an item out of a looted entity whose containers live on a component (a corpse):
//! `PlayerInventory.MoveItem`'s loot path. A `LootInventory` source or a horse is `panel_move`.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;

use crate::entity::held_parent::{on_given_to_player, on_taken_to_player};
use crate::entity::inventory::{PlayerInventory, server_update};
use crate::item::Item;
use crate::item::give::split_item;
use crate::item::moves::{MoveOpts, Moving};
use crate::loot::LootInventory;
use crate::loot::deposit_place::{remove_if_spent, source_after, split_part};
use crate::loot::panel::mark_dirty;
use crate::loot::player_loot::is_looting;
use crate::truth::ItemDefinitions;

/// [`move_out`] and `MoveItem`'s closing `ServerUpdate(0f)`.
#[allow(clippy::too_many_arguments)]
pub fn take_out(
    world: &mut World,
    looter: Entity,
    src: Entity,
    item: Item,
    container: u64,
    slot: i32,
    amount: i32,
    settle: impl FnOnce(&mut World, Item),
) -> bool {
    move_out(world, looter, src, item, container, slot, amount, settle);
    if slot >= -1 {
        server_update(world, looter);
    }
    true
}

/// `item` (found in `src`) split to `amount` into the looter's `container` (or the ideal one);
/// once something was given, `settle(world, left)` updates the source's copy (`left.amount <= 0`:
/// removed). The looter's containers stay dirty until the next `ServerUpdate`, as after a bare `Item.MoveToContainer`.
#[allow(clippy::too_many_arguments)]
pub fn move_out(
    world: &mut World,
    looter: Entity,
    src: Entity,
    item: Item,
    container: u64,
    slot: i32,
    amount: i32,
    settle: impl FnOnce(&mut World, Item),
) {
    if slot < -1 {
        return;
    }
    let take = if amount <= 0 { item.amount } else { amount.mono_clamp(1, item.amount) };
    let (item, kept) = split_part(world, src, &item, take);
    let (moved, none_left) = (item.uid, Item { amount: 0, ..item.clone() });
    let take = item.amount;
    let to = world.get::<PlayerInventory>(looter).and_then(|inv| inv.containers.container_of_uid(container));
    let rest: Option<Item> = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(looter)?;
        let res = match to {
            Some(to) => inv.containers.move_to_container(&defs, Moving::Loose(item), to, slot, MoveOpts::default()).map(|_| ()),
            None => inv.containers.give(&defs, item, None),
        };
        res.err()
    });
    let part = none_left.clone();
    let rest = rest.unwrap_or(none_left);
    let arrive = if kept.is_some() { on_given_to_player } else { on_taken_to_player };
    let spent = kept.is_some() || rest.amount <= 0;
    if rest.amount < take {
        settle(world, source_after(kept, rest));
        crate::missions::acquire::on_items_added(world);
        arrive(world, looter, moved);
    }
    remove_if_spent(world, looter, src, &part, spent);
    if is_looting(world, looter) {
        mark_dirty(world, looter);
    }
}

/// Slot 0 of `e`'s inventory, a stack at most: split off, or all of it unlocked (`LockUnlock(false)`).
pub fn take_stack(world: &mut World, e: Entity) -> Option<Item> {
    let inv = &world.get::<LootInventory>(e)?.0;
    let slot = inv.slot(0)?;
    let mut item = inv.items[slot].clone();
    let stack = world.resource::<ItemDefinitions>().get(item.itemid)?.stackable;
    if item.amount <= stack {
        item.flags &= !crate::item::item_flags::IS_LOCKED;
        settle_in(&mut world.get_mut::<LootInventory>(e)?.0, item.uid, Item { amount: 0, ..item.clone() });
        return Some(item);
    }
    let uid = world.resource_mut::<crate::entity::NetIds>().take().0;
    let mut part = split_item(world.resource::<ItemDefinitions>(), &mut item, stack, uid, None);
    if let Some(p) = &mut part {
        crate::item_create::on_item_created(world, p);
    }
    let inv = &mut world.get_mut::<LootInventory>(e)?.0;
    inv.items[slot] = item;
    inv.dirty = true;
    part
}

/// `settle` for an item `uid` in `c`: removed, or left at `left`'s amount and shares.
pub fn settle_in(c: &mut crate::item::ItemContainer, uid: u64, left: Item) {
    if let Some(i) = c.items.iter().position(|x| x.uid == uid) {
        if left.amount <= 0 {
            c.items.remove(i);
        } else {
            (c.items[i].amount, c.items[i].ownership) = (left.amount, left.ownership);
        }
        c.dirty = true;
    }
}
