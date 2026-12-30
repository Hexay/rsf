//! `Item.MoveToContainer(container)` for a loose item into a loot container; the `_gated` forms
//! ask OnMaxStackable of `owner`'s container through a [`Gate`].

use bevy_ecs::prelude::*;

use crate::entity::NetIds;
use crate::item::gate::Gate;
use crate::item::give::split_item;
use crate::item::{Item, ItemContainer};
use crate::truth::ItemDefinitions;

/// `Item.MoveToContainer(container)` for a loose item: onto the highest-slot stack of the same
/// item with room (again for the rest, as vanilla recurses; ownership migrates), else the first
/// free slot; the rest comes back when neither. Over the container's `maxStackSize` a new item of
/// that size goes in and the rest is lost: vanilla returns true and leaves it without a container.
/// `move_to_with`: for a container borrowed from the world (`uid` draws the new item's).
/// TODO(exact): OnItemSplit is not asked for that new item.
pub fn move_to(world: &mut World, c: &mut ItemContainer, item: Item) -> Option<Item> {
    rest(place_in(world, c, item, &mut Gate::open()))
}

pub(crate) fn move_to_with(defs: &ItemDefinitions, c: &mut ItemContainer, item: Item, uid: impl FnOnce() -> u64) -> Option<Item> {
    rest(place(defs, c, item, &mut Gate::open(), uid))
}

fn place_in(world: &mut World, c: &mut ItemContainer, item: Item, gate: &mut Gate) -> Placed {
    let mut part = None;
    let placed = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        place(&defs, c, item, gate, || *part.insert(world.resource_mut::<NetIds>().take().0))
    });
    if let Some(i) = part.and_then(|uid| c.find(uid)) {
        crate::item_create::on_item_created(world, &mut c.items[i]);
    }
    placed
}

/// [`move_to`] into `owner`'s loot container `c` (in the world or taken out of it).
pub fn move_to_gated(world: &mut World, owner: Entity, c: &mut ItemContainer, item: Item) -> Option<Item> {
    let mut gate = settle(world, Some(owner), c, &item);
    rest(place_in(world, c, item, &mut gate))
}

/// `MoveToContainer` (gated when `owner` is known) or else `Item.Remove` (its held entity
/// killed); a fully stacked item is removed too. `false`: `MoveToContainer` failed.
pub fn move_or_remove(world: &mut World, owner: Option<Entity>, c: &mut ItemContainer, item: Item) -> bool {
    let mut gate = settle(world, owner, c, &item);
    let (gone, moved) = match place_in(world, c, item, &mut gate) {
        Placed::Inserted => return true,
        Placed::Stacked(gone) => (gone, true),
        Placed::Rest(gone) => (gone, false),
    };
    crate::building::pay::remove_item(world, &gone);
    moved
}

/// `MoveToContainer` (gated when `owner` is known): a fully stacked item is removed; what found no
/// room comes back (vanilla's caller drops it).
pub(crate) fn move_or_rest(world: &mut World, owner: Option<Entity>, c: &mut ItemContainer, item: Item) -> Option<Item> {
    let mut gate = settle(world, owner, c, &item);
    match place_in(world, c, item, &mut gate) {
        Placed::Inserted => None,
        Placed::Stacked(gone) => {
            crate::building::pay::remove_item(world, &gone);
            None
        }
        Placed::Rest(rest) => Some(rest),
    }
}

fn settle(world: &mut World, owner: Option<Entity>, c: &ItemContainer, item: &Item) -> Gate {
    let Some(owner) = owner else { return Gate::open() };
    crate::plugins::stack_hooks::settle_max(world, owner, |w, gate| {
        place(w.resource::<ItemDefinitions>(), &mut c.clone(), item.clone(), gate, || 0);
    })
}

/// Where `place` put an item: a fully stacked item is spent (vanilla `Remove`s it).
enum Placed {
    Inserted,
    Stacked(Item),
    Rest(Item),
}

fn rest(p: Placed) -> Option<Item> {
    match p {
        Placed::Inserted | Placed::Stacked(_) => None,
        Placed::Rest(rest) => Some(rest),
    }
}

fn place(defs: &ItemDefinitions, c: &mut ItemContainer, mut item: Item, gate: &mut Gate, uid: impl FnOnce() -> u64) -> Placed {
    loop {
        let cr: &ItemContainer = c;
        let stack = cr
            .items
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.itemid == item.itemid && {
                    let max = gate.max_stack(cr, s);
                    s.amount < max && s.can_stack(defs, max, &item)
                }
            })
            .max_by_key(|(_, s)| s.position)
            .map(|(i, _)| i);
        let Some(i) = stack else { break };
        let max = gate.max_stack(c, &c.items[i]);
        let s = &mut c.items[i];
        let n = (max - s.amount).min(item.amount);
        s.amount += n;
        s.keep_shorter_times(defs, &item);
        item.amount -= n;
        item.migrate_ownership(s, n);
        c.dirty = true;
        if item.amount == 0 {
            return Placed::Stacked(item);
        }
    }
    if !c.can_accept_item(defs, &item, -1) {
        return Placed::Rest(item);
    }
    item.position = -1;
    let n = c.limit(item.amount);
    if n < item.amount && (0..c.capacity).any(|s| !c.slot_taken(s)) {
        item = split_item(defs, &mut item, n, uid(), None).unwrap_or(item);
    }
    c.insert(item).map_or_else(Placed::Rest, |_| Placed::Inserted)
}
