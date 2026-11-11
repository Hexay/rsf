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
/// since the last call; clears them all.
#[crate::probe::hit]
pub fn take_dirty(c: &mut ItemContainer) -> bool {
    let mut dirty = std::mem::take(&mut c.dirty);
    for n in c.items.iter_mut().filter_map(|i| i.contents.as_deref_mut()) {
        dirty |= take_dirty(n);
    }
    dirty
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::container::Accept;
    use crate::item::Item;

    fn item(uid: u64) -> Item {
        Item::new(uid, &crate::truth::ItemDefinition::default(), 1, 0)
    }

    #[test]
    fn a_nested_change_dirties_the_root_once() {
        let mut root = ItemContainer::server_initialize(1, 4, 0, 0, Accept::Any);
        let mut holder = item(10);
        holder.contents = Some(Box::new(ItemContainer::server_initialize(2, 4, 0, 0, Accept::Any)));
        root.insert(holder).unwrap();
        take_dirty(&mut root);
        assert!(!take_dirty(&mut root));
        container_mut(&mut root, 2).unwrap().insert(item(50)).unwrap();
        assert!(!root.dirty, "only the nested container is marked");
        assert!(take_dirty(&mut root));
        assert!(!take_dirty(&mut root));
        assert_eq!(holder_mut(&mut root, 50).map(|c| c.uid), Some(2));
        assert!(container(&root, 2).is_some() && container(&root, 3).is_none());
    }
}
