//! Taking an item out of a looted entity whose containers live on a component (a corpse, a
//! horse): `PlayerInventory.MoveItem`'s loot path. A `LootInventory` source is `panel_move`.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;

use crate::entity::inventory::{PlayerInventory, server_update};
use crate::item::Item;
use crate::item::give::{SplitAnswer, split_item};
use crate::item::moves::{MoveOpts, Moving};
use crate::loot::LootInventory;
use crate::loot::panel::mark_dirty;
use crate::truth::ItemDefinitions;

/// `item` (found in `src`) split to `amount` into the looter's `container` (or the ideal one);
/// once something was given, `settle(world, left)` updates the source's copy (`left <= 0`:
/// removed).
#[allow(clippy::too_many_arguments)]
pub fn take_out(
    world: &mut World,
    looter: Entity,
    src: Entity,
    mut item: Item,
    container: u64,
    slot: i32,
    amount: i32,
    settle: impl FnOnce(&mut World, i32),
) -> bool {
    if slot < -1 {
        return true;
    }
    let take = if amount <= 0 { item.amount } else { amount.mono_clamp(1, item.amount) };
    let (had, answer) = (item.amount, crate::plugins::stack_hooks::item_split(world, src, &item, take));
    if take < item.amount {
        // Item.SplitItem: the part taken is a new item.
        item.uid = world.resource_mut::<crate::entity::NetIds>().take().0;
        item.held_entity = 0;
    }
    item.amount = take;
    if let Some(part) = answer.as_ref().and_then(|a| a.part(world.resource::<ItemDefinitions>(), item.uid)) {
        item = part;
    }
    let take = item.amount;
    let moved = item.uid;
    let to = world.get::<PlayerInventory>(looter).and_then(|inv| inv.containers.container_of_uid(container));
    let rest: Option<Item> = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(looter)?;
        let res = match to {
            Some(to) => inv.containers.move_to_container(&defs, Moving::Loose(item), to, slot, MoveOpts::default()).map(|_| ()),
            None => inv.containers.give(&defs, item, None),
        };
        res.err()
    });
    let rest = rest.as_ref().map_or(0, |r| r.amount);
    let (given, left) = (take - rest, SplitAnswer::source_after(answer.as_ref(), had, take, rest));
    if given > 0 {
        settle(world, left);
        crate::entity::held_parent::on_given_to_player(world, looter, moved);
    }
    mark_dirty(world, looter);
    server_update(world, looter);
    true
}

/// Slot 0 of `e`'s inventory, a stack at most: split off, or all of it unlocked (`LockUnlock(false)`).
pub fn take_stack(world: &mut World, e: Entity) -> Option<Item> {
    let inv = &world.get::<LootInventory>(e)?.0;
    let slot = inv.slot(0)?;
    let mut item = inv.items[slot].clone();
    let stack = world.resource::<ItemDefinitions>().get(item.itemid)?.stackable;
    if item.amount <= stack {
        item.flags &= !crate::item::item_flags::IS_LOCKED;
        settle_in(&mut world.get_mut::<LootInventory>(e)?.0, item.uid, 0);
        return Some(item);
    }
    let uid = world.resource_mut::<crate::entity::NetIds>().take().0;
    let part = split_item(world.resource::<ItemDefinitions>(), &mut item, stack, uid, None);
    let inv = &mut world.get_mut::<LootInventory>(e)?.0;
    inv.items[slot] = item;
    inv.dirty = true;
    part
}

/// `settle` for an item `uid` in `c`: removed, or left at `left`.
pub fn settle_in(c: &mut crate::item::ItemContainer, uid: u64, left: i32) {
    if let Some(i) = c.items.iter().position(|x| x.uid == uid) {
        if left <= 0 {
            c.items.remove(i);
        } else {
            c.items[i].amount = left;
        }
        c.dirty = true;
    }
}
