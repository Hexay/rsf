//! `PlayerInventory.FindItemByUID` whole: an item in the player's containers, in one of their items (a worn
//! backpack) or in the open loot, and what an item command does to it there.

use bevy_ecs::prelude::*;

use super::nested;
use super::panel::Looting;
use super::player_loot::{LootRef, container, with_mut};
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIndex};
use crate::item::container::Accept;
use crate::item::container_flags::IS_LOCKED;
use crate::item::moves::{Containers, MoveOpts, Moving, WEAR};
use crate::item::removes::{ItemRemoves, Removal};
use crate::item::{Item, ItemContainer, item_flags};
use crate::truth::ItemDefinitions;

/// `Item.GetRootContainer()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Root {
    Own(usize),
    Loot(LootRef),
}

/// A container: its root and its uid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Home {
    pub root: Root,
    pub uid: u64,
}

pub struct Found {
    pub item: Item,
    /// `item.parent`.
    pub parent: Home,
    /// The root's uid: `parent.uid` for an item in no other one.
    pub root_uid: u64,
    /// `item.IsLocked() || item.parent.IsLocked()`.
    pub locked: bool,
}

/// port: PlayerInventory.FindItemByUID — main, belt, wear, then `PlayerLoot.FindItem`, each with its items' contents.
#[crate::probe::hit]
pub fn find(world: &World, player: Entity, uid: u64) -> Option<Found> {
    let own = world.get::<PlayerInventory>(player)?.containers.0.iter().enumerate().map(|(i, c)| (Root::Own(i), c));
    let refs = world.get::<Looting>(player).into_iter().flat_map(|l| l.containers.iter().copied());
    let loot = refs.filter_map(|r| Some((Root::Loot(r), container(world, r)?)));
    own.chain(loot).find_map(|(root, c)| {
        let (holder, item) = nested::holder(c, uid)?;
        let locked = item.has_flag(item_flags::IS_LOCKED) || holder.flags & IS_LOCKED != 0;
        Some(Found { item: item.clone(), parent: Home { root, uid: holder.uid }, root_uid: c.uid, locked })
    })
}

pub fn item(world: &World, player: Entity, uid: u64) -> Option<Item> {
    find(world, player, uid).map(|f| f.item)
}

/// `item.GetHeldEntity()` of the item `uid`.
pub fn held_entity(world: &World, player: Entity, uid: u64) -> Option<Entity> {
    let held = item(world, player, uid)?.held_entity;
    world.resource::<NetIndex>().0.get(&NetId(held)).copied()
}

fn with_root<R>(world: &mut World, player: Entity, root: Root, f: impl FnOnce(&mut ItemContainer) -> R) -> Option<R> {
    match root {
        Root::Own(i) => world.get_mut::<PlayerInventory>(player).map(|mut inv| f(&mut inv.containers.0[i])),
        Root::Loot(r) => with_mut(world, r, f),
    }
}

/// The holder's and the root's `MarkDirty`, then the looters' (`ItemContainer.onDirty`).
fn mark(world: &mut World, player: Entity, home: Home) {
    with_root(world, player, home.root, |c| {
        c.dirty = true;
        if let Some(h) = nested::container_mut(c, home.uid) {
            h.dirty = true;
        }
    });
    if let Root::Loot(r) = home.root {
        told(world, r);
    }
}

fn told(world: &mut World, r: LootRef) {
    crate::deployable::farm::bench::loot_dirty(world, r.holder());
    match r {
        LootRef::Inventory(e) => crate::deployable::on_inventory_dirty(world, e),
        LootRef::Horse(e, _) => crate::vehicle::horse_inventory::loot::on_inventory_dirty(world, e),
        _ => {}
    }
}

/// `item.MarkDirty()`.
pub fn mark_dirty(world: &mut World, player: Entity, uid: u64) {
    edit(world, player, uid, |_| {});
}

/// `f` on the item, then its `MarkDirty`.
pub fn edit(world: &mut World, player: Entity, uid: u64, f: impl FnOnce(&mut Item)) {
    let Some(parent) = find(world, player, uid).map(|f| f.parent) else { return };
    with_root(world, player, parent.root, |c| {
        if let Some(h) = nested::holder_mut(c, uid)
            && let Some(i) = h.find(uid)
        {
            f(&mut h.items[i]);
        }
    });
    mark(world, player, parent);
}

/// port: Item.UseItem — wherever [`find`] finds it; used up, it waits listed at 0 for DoRemoves.
#[crate::probe::hit]
pub fn use_items(world: &mut World, player: Entity, uid: u64, n: i32) {
    let Some(found) = find(world, player, uid) else { return };
    let Root::Loot(r) = found.parent.root else {
        return crate::building::pay::use_items(world, player, uid, n);
    };
    let n = crate::plugins::item_hooks::item_use_in(world, r.holder(), uid, n);
    if n <= 0 {
        return;
    }
    let used_up = with_mut(world, r, |c| {
        let holder = nested::holder_mut(c, uid)?;
        let i = holder.find(uid)?;
        let used_up = crate::item::take::use_item(&mut holder.items[i], n);
        if used_up {
            holder.items[i].set_removed();
            holder.items[i].held_entity = 0;
        }
        Some(used_up)
    });
    if used_up.flatten() != Some(true) {
        return mark(world, player, found.parent);
    }
    crate::building::pay::remove_item(world, &found.item);
    world.get_resource_or_init::<ItemRemoves>().0.push(Removal::Looted(r, uid));
}

/// port: Item.DoRemove — a used-up item leaves the looted container `r`.
#[crate::probe::hit]
pub fn do_remove(world: &mut World, r: LootRef, uid: u64) {
    let gone = with_mut(world, r, |c| {
        let top = c.items.iter().find(|i| i.uid == uid).cloned();
        nested::drop_removed(c, uid);
        c.dirty = true;
        top
    });
    after_leaving(world, r, gone.flatten().as_ref());
}

/// `item`: the one that left the container itself, not one of its items'.
fn after_leaving(world: &mut World, r: LootRef, item: Option<&Item>) {
    match (r, item) {
        (LootRef::Inventory(e), Some(item)) => crate::base::storage::after_take(world, e, item, true),
        (LootRef::Player(p, WEAR), Some(_)) => crate::entity::player_inv_events::on_clothing_changed(world, p),
        _ => {}
    }
    told(world, r);
}

/// `item.SplitItem(n)` of a found item: the part, in no container.
pub fn split(world: &mut World, player: Entity, found: &Found, n: i32) -> Option<Item> {
    let answer = crate::plugins::stack_hooks::item_split(world, player, &found.item, n);
    let new_uid = world.resource_mut::<crate::entity::NetIds>().take().0;
    let part = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        with_root(world, player, found.parent.root, |c| {
            let h = nested::holder_mut(c, found.item.uid)?;
            let i = h.find(found.item.uid)?;
            crate::item::give::split_item(&defs, &mut h.items[i], n, new_uid, answer.as_ref())
        })
    });
    let mut part = part.flatten()?;
    mark(world, player, found.parent);
    crate::item_create::on_item_created(world, &mut part);
    Some(part)
}

/// `item.RemoveFromContainer()`, with the `position` it had.
pub fn take(world: &mut World, player: Entity, uid: u64) -> Option<(Item, i32)> {
    let found = find(world, player, uid)?;
    let (parent, slot) = (found.parent, found.item.position);
    let item = with_root(world, player, parent.root, |c| nested::holder_mut(c, uid)?.remove(uid))??;
    mark(world, player, parent);
    if let Root::Loot(r) = parent.root {
        after_leaving(world, r, (parent.uid == found.root_uid).then_some(&found.item));
    }
    Some((item, slot))
}

/// `item.MoveToContainer(home, slot)` of a loose item; what does not fit comes back.
pub fn put(world: &mut World, player: Entity, home: Home, item: Item, slot: i32) -> Result<(), Item> {
    let into = |c: &mut ItemContainer, defs: &ItemDefinitions, item: Item| {
        let Some(h) = nested::container_mut(c, home.uid) else { return Err(item) };
        let none = || ItemContainer::server_initialize(0, 0, 0, 0, Accept::Any);
        let mut view = Containers([std::mem::replace(h, none()), none(), none()]);
        let moved = view.move_to_container(defs, Moving::Loose(item), 0, slot, MoveOpts::default()).map(drop);
        std::mem::swap(h, &mut view.0[0]);
        h.dirty |= moved.is_ok();
        c.dirty |= moved.is_ok();
        moved
    };
    let r = match home.root {
        Root::Own(i) => return crate::gather::give::place(world, player, item, |c, defs, item| into(&mut c.0[i], defs, item)),
        Root::Loot(r) => r,
    };
    if container(world, r).is_none() {
        return Err(item);
    }
    let uid = item.uid;
    let moved = world.resource_scope(|world, defs: Mut<ItemDefinitions>| with_mut(world, r, |c| into(c, &defs, item)));
    if let Some(Err(item)) = moved {
        return Err(item);
    }
    if let LootRef::Inventory(e) = r {
        crate::entity::nested_loot::entered_box(world, Some(player), e, uid);
    }
    told(world, r);
    Ok(())
}
