//! Item containers inside a looted container (a backpack's or a weapon's `Item.contents`):
//! `PlayerLoot.FindContainer` / `FindItem` reach them, and their `MarkDirty` climbs to the
//! looted container (`ItemContainer.MarkDirty` → `parent.MarkDirty` → `Item.MarkDirty` → its
//! container), whose `onDirty` re-sends the panel.

use crate::item::ItemContainer;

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
