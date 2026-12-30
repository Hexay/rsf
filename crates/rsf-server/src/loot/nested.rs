//! Item containers inside a looted container (a backpack's or a weapon's `Item.contents`):
//! `PlayerLoot.FindContainer` / `FindItem` reach them, and their `MarkDirty` climbs to the
//! looted container (`ItemContainer.MarkDirty` → `parent.MarkDirty` → `Item.MarkDirty` → its
//! container), whose `onDirty` re-sends the panel.

use bevy_ecs::prelude::*;

use crate::gather::give::GiveReason;
use crate::item::moves::Containers;
use crate::item::{Item, ItemContainer, container_flags};
use crate::truth::ItemDefinitions;

/// port: ItemContainer.FindContainer — `c` itself or a container nested in its items' contents.
#[crate::probe::hit]
pub fn container_mut(c: &mut ItemContainer, uid: u64) -> Option<&mut ItemContainer> {
    if c.uid == uid {
        return Some(c);
    }
    c.items
        .iter_mut()
        .filter_map(|i| i.contents.as_deref_mut())
        .find_map(|n| container_mut(n, uid))
}

/// [`container_mut`], shared.
pub fn container(c: &ItemContainer, uid: u64) -> Option<&ItemContainer> {
    if c.uid == uid {
        return Some(c);
    }
    c.items
        .iter()
        .filter_map(|i| i.contents.as_deref())
        .find_map(|n| container(n, uid))
}

/// `uid` is the contents of a backpack in `c` (or deeper) whose container isn't a worn one:
/// `ItemModBackpack.CanAcceptItem` refuses everything there.
pub fn closed_backpack(c: &ItemContainer, defs: &ItemDefinitions, uid: u64) -> bool {
    let worn = c.flags & container_flags::CLOTHING != 0;
    let is_backpack = |i: &Item| defs.get(i.itemid).and_then(|d| d.wear.as_ref()).is_some_and(|w| w.backpack_filled_volume.is_some());
    c.items.iter().any(|i| match i.contents.as_deref() {
        Some(n) if n.uid == uid => !worn && is_backpack(i),
        Some(n) => closed_backpack(n, defs, uid),
        None => false,
    })
}

/// `PlayerInventory.FindContainer` without the open loot: the player's own three, nested included.
pub fn find(cs: &Containers, uid: u64) -> Option<&ItemContainer> {
    cs.0.iter().find_map(|c| container(c, uid))
}

fn first<'a>(c: &'a ItemContainer, want: &impl Fn(&Item) -> bool) -> Option<&'a Item> {
    let valid = || c.items.iter().filter(|i| i.is_valid());
    valid().find(|i| want(i)).or_else(|| valid().filter_map(|i| i.contents.as_deref()).find_map(|n| first(n, want)))
}

/// Whether item `uid` waits in `c`, nested included, for `ItemManager.DoRemoves`.
pub fn lists_removed(c: &ItemContainer, uid: u64) -> bool {
    c.items.iter().any(|i| i.uid == uid && !i.is_valid() || i.contents.as_deref().is_some_and(|n| lists_removed(n, uid)))
}

/// `Item.DoRemove`'s `RemoveFromContainer` of the removed item `uid` in `c`, nested included.
pub fn drop_removed(c: &mut ItemContainer, uid: u64) {
    if c.items.iter().any(|i| i.uid == uid && !i.is_valid()) {
        c.remove(uid);
        return;
    }
    if let Some(n) = c.items.iter_mut().filter_map(|i| i.contents.as_deref_mut()).find(|n| lists_removed(n, uid)) {
        drop_removed(n, uid);
    }
}

/// `ItemContainer.FindItemByUID` with the container that holds the item.
pub fn holder(c: &ItemContainer, uid: u64) -> Option<(&ItemContainer, &Item)> {
    let valid = || c.items.iter().filter(|i| i.is_valid());
    let here = valid().find(|i| i.uid == uid).map(|i| (c, i));
    here.or_else(|| valid().filter_map(|i| i.contents.as_deref()).find_map(|n| holder(n, uid)))
}

/// Whether item `uid` lies in `c`, nested included.
pub fn holds(c: &ItemContainer, uid: u64) -> bool {
    first(c, &|i| i.uid == uid).is_some()
}

/// `PlayerInventory.FindItemByUID`: main, belt, wear, each with its items' contents.
pub fn item(cs: &Containers, uid: u64) -> Option<&Item> {
    cs.0.iter().find_map(|c| first(c, &|i| i.uid == uid))
}

pub fn item_mut(cs: &mut Containers, uid: u64) -> Option<&mut Item> {
    let holder = cs.0.iter_mut().find_map(|c| holder_mut(c, uid))?;
    let i = holder.find(uid)?;
    Some(&mut holder.items[i])
}

/// `ItemContainer.parent`: the item whose contents container `uid` is.
pub fn owner(cs: &Containers, uid: u64) -> Option<&Item> {
    cs.0.iter().find_map(|c| first(c, &|i| i.contents.as_deref().is_some_and(|n| n.uid == uid)))
}

/// `Item.parent` of the player's item `uid`, nested included.
pub fn parent(cs: &Containers, uid: u64) -> Option<&ItemContainer> {
    let top = cs.0.iter().find(|c| c.find(uid).is_some());
    top.or_else(|| cs.0.iter().find_map(|c| first(c, &|i| i.contents.as_deref().is_some_and(|n| n.find(uid).is_some())))?.contents.as_deref())
}

/// The container directly holding item `uid` (`FindItemByUID` → its `parent`), nested included.
pub fn holder_mut(c: &mut ItemContainer, uid: u64) -> Option<&mut ItemContainer> {
    if c.find(uid).is_some() {
        return Some(c);
    }
    c.items
        .iter_mut()
        .filter_map(|i| i.contents.as_deref_mut())
        .find_map(|n| holder_mut(n, uid))
}

/// Where MoveToContainer without a slot meets an attachment `item` conflicts with, before a free
/// slot that takes it: the swap's target.
pub fn conflict_slot(c: &ItemContainer, defs: &ItemDefinitions, item: &Item) -> Option<i32> {
    let first = (0..c.capacity).find(|&i| match c.slot(i) {
        Some(s) => c.slots_conflict(defs, &c.items[s], item),
        None => c.can_accept_item(defs, item, i),
    })?;
    c.slot_taken(first).then_some(first)
}

/// Item.RemoveConflictingSlots, first half: the attachments the arrived item `uid` pushes out of `c`.
pub fn take_conflicting(c: &mut ItemContainer, defs: &ItemDefinitions, uid: u64) -> Vec<Item> {
    let Some(new) = c.find(uid).map(|i| c.items[i].clone()) else { return Vec::new() };
    let out: Vec<u64> = c.items.iter().filter(|i| i.uid != uid && c.slots_conflict(defs, i, &new)).map(|i| i.uid).collect();
    out.into_iter().filter_map(|i| c.remove(i)).collect()
}

/// Item.RemoveConflictingSlots, second half: `BasePlayer.GiveItem` of each.
/// TODO(exact): vanilla gives them before a swap's displaced item lands, so one can take its slot.
pub fn give_conflicting(world: &mut World, player: Entity, items: Vec<Item>) {
    for mut item in items {
        crate::entity::held_parent::on_left_player(world, &mut item);
        crate::gather::give::give_item(world, player, item, GiveReason::Generic);
    }
}

/// port: ItemContainer.MarkDirty's parent chain — whether `c` or any container under it changed
/// since the last call; clears them all. The owner's caches first: `entity::contents_dirty::apply`.
#[crate::probe::hit]
pub fn take_dirty(c: &mut ItemContainer) -> bool {
    let mut dirty = std::mem::take(&mut c.dirty) | std::mem::take(&mut c.unsent);
    for n in c.items.iter_mut().filter_map(|i| i.contents.as_deref_mut()) {
        dirty |= take_dirty(n);
    }
    dirty
}
