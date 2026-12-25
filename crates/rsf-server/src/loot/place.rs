//! `Item.MoveToContainer(container)` for a loose item into a loot container; the `_gated` forms
//! ask OnMaxStackable of `owner`'s container through a [`Gate`].

use bevy_ecs::prelude::*;

use crate::item::gate::Gate;
use crate::item::{Item, ItemContainer};
use crate::truth::ItemDefinitions;

/// `Item.MoveToContainer(container)` for a loose item: onto the highest-slot stack of the same
/// item with room (again for the rest, as vanilla recurses; ownership migrates), else the first
/// free slot; the rest comes back when neither. `move_to_with`: for a container borrowed from
/// the world.
pub fn move_to(world: &World, c: &mut ItemContainer, item: Item) -> Option<Item> {
    move_to_with(world.resource::<ItemDefinitions>(), c, item)
}

pub(crate) fn move_to_with(defs: &ItemDefinitions, c: &mut ItemContainer, item: Item) -> Option<Item> {
    rest(place(defs, c, item, &mut Gate::open()))
}

/// [`move_to`] into `owner`'s loot container `c` (in the world or taken out of it).
pub fn move_to_gated(world: &mut World, owner: Entity, c: &mut ItemContainer, item: Item) -> Option<Item> {
    let mut gate = settle(world, Some(owner), c, &item);
    rest(place(world.resource::<ItemDefinitions>(), c, item, &mut gate))
}

/// `MoveToContainer` (gated when `owner` is known) or else `Item.Remove` (its held entity
/// killed); a fully stacked item is removed too. `false`: `MoveToContainer` failed.
pub fn move_or_remove(world: &mut World, owner: Option<Entity>, c: &mut ItemContainer, item: Item) -> bool {
    let mut gate = settle(world, owner, c, &item);
    let (gone, moved) = match place(world.resource::<ItemDefinitions>(), c, item, &mut gate) {
        Placed::Inserted => return true,
        Placed::Stacked(gone) => (gone, true),
        Placed::Rest(gone) => (gone, false),
    };
    crate::building::pay::remove_item(world, &gone);
    moved
}

/// `MoveToContainer`, ungated: a fully stacked item is removed; what found no room comes back
/// (vanilla's caller drops it).
pub(crate) fn move_or_rest(world: &mut World, c: &mut ItemContainer, item: Item) -> Option<Item> {
    match place(world.resource::<ItemDefinitions>(), c, item, &mut Gate::open()) {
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
        place(w.resource::<ItemDefinitions>(), &mut c.clone(), item.clone(), gate);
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

fn place(defs: &ItemDefinitions, c: &mut ItemContainer, mut item: Item, gate: &mut Gate) -> Placed {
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
    c.insert(item).map_or_else(Placed::Rest, |_| Placed::Inserted)
}
