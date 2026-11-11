//! An oven's container side: the oven half of `Item.MoveToContainer` (cooked items and player
//! deposits), `OnItemAddedOrRemoved`, and dirty tracking for its looters.

use bevy_ecs::prelude::*;

use super::oven::{self, ITEM_COOKING, ITEM_ON_FIRE, can_stack, ideal_slot, item_filter};
use crate::item::Item;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::truth::ItemDefinitions;
use crate::truth::base_fields::OvenFields;

/// `ItemContainer.MarkDirty` since the looters were last told (`onDirty` → `PlayerLoot.MarkDirty`).
#[derive(Component, Debug, Default)]
pub struct ContainerDirty;

/// `Item.MarkDirty` of one of the oven's items (or the container's own).
pub fn touch(world: &mut World, e: Entity) {
    if let Some(mut c) = world.get_mut::<LootInventory>(e) {
        c.0.dirty = true;
    }
    world.entity_mut(e).insert(ContainerDirty);
}

/// The oven's items, mutably, with the definitions.
pub fn with_items<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut Vec<Item>, &ItemDefinitions) -> R) -> Option<R> {
    world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<LootInventory>(e)?;
        Some(f(&mut inv.0.items, &defs))
    })
}

/// port: Item.MoveToContainer into an oven — `target` -1 resolves to the highest stackable
/// slot, then `GetIdealSlot`, then the first free slot `CanMoveTo` (ItemFilter) accepts; an
/// occupied slot stacks (an auto-placed remainder moves on) and never swaps (TODO). The part
/// that did not move comes back.
#[crate::probe::hit]
pub fn move_into(world: &mut World, e: Entity, f: &OvenFields, mut item: Item, target: i32, by_player: bool) -> Result<(), Item> {
    let Some(c) = world.get::<LootInventory>(e).map(|c| c.0.clone()) else {
        return Err(item);
    };
    let auto = target == -1;
    let mut target = target;
    if auto {
        for s in c.items.iter().filter(|s| s.itemid == item.itemid) {
            if s.position > target && can_stack(s, &item) && s.amount < c.max_stackable(s) {
                target = s.position;
            }
        }
        if target == -1 {
            target = ideal_slot(world, f, &c, &item);
        }
        if target == -1 {
            target = (0..c.capacity)
                .find(|&i| c.slot(i).is_none() && item_filter(world, f, &item, i, by_player))
                .unwrap_or(-1);
        }
    }
    if target == -1 || target >= c.capacity || !item_filter(world, f, &item, target, by_player) {
        return Err(item);
    }
    if let Some(si) = c.slot(target) {
        let s = &c.items[si];
        let max = c.max_stackable(s);
        if !can_stack(s, &item) || s.amount >= max {
            return Err(item);
        }
        let n = (max - s.amount).min(item.amount);
        with_items(world, e, |items, _| items[si].amount += n);
        touch(world, e);
        item.amount -= n;
        if item.amount <= 0 {
            return Ok(());
        }
        return if auto { move_into(world, e, f, item, -1, by_player) } else { Err(item) };
    }
    item.position = target;
    let uid = item.uid;
    with_items(world, e, |items, _| items.push(item));
    on_added(world, e, uid);
    Ok(())
}

/// port: BaseOven.OnItemAddedOrRemoved (added) — `cookTimeLeft = cookTime`, OnFire / Cooking
/// cleared; `UpdateIsCooking`.
#[crate::probe::hit]
pub fn on_added(world: &mut World, e: Entity, uid: u64) {
    with_items(world, e, |items, defs| {
        if let Some(i) = items.iter_mut().find(|i| i.uid == uid) {
            if let Some(c) = defs.get(i.itemid).and_then(|d| d.base.as_ref()?.cookable.as_ref()) {
                i.cook_time = c.cook_time;
            }
            i.flags &= !(ITEM_ON_FIRE | ITEM_COOKING);
        }
    });
    touch(world, e);
    oven::update_is_cooking(world, e);
}

/// port: BaseOven.OnItemAddedOrRemoved (removed): `UpdateIsCooking`.
#[crate::probe::hit]
pub fn on_removed(world: &mut World, e: Entity) {
    oven::update_is_cooking(world, e);
}

/// `ItemContainer.onDirty` → `PlayerLoot.MarkDirty` of everyone looting the oven, once dirty.
pub fn mark_looters(world: &mut World, e: Entity) {
    if world.entity_mut(e).take::<ContainerDirty>().is_none() {
        return;
    }
    let looters: Vec<Entity> = world
        .query::<(Entity, &Looting)>()
        .iter(world)
        .filter(|(_, l)| l.source == Some(e))
        .map(|(p, _)| p)
        .collect();
    for p in looters {
        crate::loot::panel::mark_dirty(world, p);
    }
}
