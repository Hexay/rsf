//! `ItemContainer` owner lookups and recursive searches.

use super::{ContainerRef, ItemGraph, ItemRef};

#[crate::probe::methods]
impl ItemGraph {
    /// port: ItemContainer.GetEntityOwner — up to 10 levels: an entity owner, a player owner, or
    /// (`return_held`) the parent item's held entity.
    #[crate::probe::hit]
    pub fn container_entity_owner(&self, c: ContainerRef, return_held: bool) -> Option<u64> {
        let mut cur = c;
        for _ in 0..10 {
            let ct = self.container(cur);
            if let Some(e) = self.entity_ref(ct.entity_owner) {
                return Some(e);
            }
            if let Some(p) = self.entity_ref(ct.player_owner) {
                return Some(p);
            }
            if return_held
                && let Some(h) = ct.parent.and_then(|p| self.item_held_entity(p))
            {
                return Some(h);
            }
            let next = ct.parent.and_then(|p| self.item(p).parent);
            match next {
                Some(n) if n != cur => cur = n,
                _ => return None,
            }
        }
        None
    }

    /// port: ItemContainer.FindItemByUID — valid items only, each searched through its contents.
    #[crate::probe::hit]
    pub fn container_find_item_by_uid(&self, c: ContainerRef, uid: u64) -> Option<ItemRef> {
        self.container(c)
            .item_list
            .iter()
            .filter(|&&i| self.item_is_valid(i))
            .find_map(|&i| self.item_find_item(i, uid))
    }

    /// port: Item.FindItem
    #[crate::probe::hit]
    pub fn item_find_item(&self, i: ItemRef, uid: u64) -> Option<ItemRef> {
        if self.item(i).uid == uid {
            return Some(i);
        }
        self.item(i).contents.and_then(|c| self.container_find_item_by_uid(c, uid))
    }

    /// port: ItemContainer.FindContainer
    #[crate::probe::hit]
    pub fn container_find_container(&self, c: ContainerRef, uid: u64) -> Option<ContainerRef> {
        if self.container(c).uid == uid {
            return Some(c);
        }
        self.container(c)
            .item_list
            .iter()
            .filter_map(|&i| self.item(i).contents)
            .find_map(|ch| self.container_find_container(ch, uid))
    }

    /// port: ItemContainer.FindItemByItemID
    #[crate::probe::hit]
    pub fn container_find_item_by_itemid(&self, c: ContainerRef, itemid: i32) -> Option<ItemRef> {
        self.container(c).item_list.iter().copied().find(|&i| self.item(i).itemid == itemid)
    }

    /// port: ItemContainer.FindItemByItemName — `itemid` = `ItemManager.FindItemDefinition(name)`'s.
    #[crate::probe::hit]
    pub fn container_find_item_by_name(&self, c: ContainerRef, itemid: Option<i32>) -> Option<ItemRef> {
        self.container_find_item_by_itemid(c, itemid?)
    }

    /// port: ItemContainer.FindItemsByItemID(Int32,BufferList)
    #[crate::probe::hit]
    pub fn container_find_items_by_itemid(&self, c: ContainerRef, itemid: i32, found: &mut Vec<ItemRef>) {
        found.extend(self.container(c).item_list.iter().copied().filter(|&i| self.item(i).itemid == itemid));
    }

    /// port: ItemContainer.TryGetItemAtSlot
    #[crate::probe::hit]
    pub fn container_try_get_item_at_slot(&self, c: ContainerRef, slot: i32) -> Option<ItemRef> {
        self.container_get_slot(c, slot)
    }

    /// port: ItemContainer.GetSlot
    #[crate::probe::hit]
    pub fn container_get_slot(&self, c: ContainerRef, slot: i32) -> Option<ItemRef> {
        if slot == -1 {
            return None;
        }
        self.container(c).item_list.iter().copied().find(|&i| self.item(i).position == slot)
    }

    /// port: ItemContainer.OnChanged
    #[crate::probe::hit]
    pub fn container_on_changed(&mut self, c: ContainerRef) {
        let mut i = 0;
        while i < self.container(c).item_list.len() {
            let it = self.container(c).item_list[i];
            self.item_on_changed(it);
            i += 1;
        }
    }

    /// port: ItemContainer.OnMovedToWorld
    #[crate::probe::hit]
    pub fn container_on_moved_to_world(&mut self, c: ContainerRef) {
        let mut i = 0;
        while i < self.container(c).item_list.len() {
            let it = self.container(c).item_list[i];
            self.item_on_moved_to_world(it);
            i += 1;
        }
    }

    /// port: ItemContainer.OnRemovedFromWorld
    #[crate::probe::hit]
    pub fn container_on_removed_from_world(&mut self, c: ContainerRef) {
        let mut i = 0;
        while i < self.container(c).item_list.len() {
            let it = self.container(c).item_list[i];
            self.item_on_removed_from_world(it);
            i += 1;
        }
    }

    /// port: ItemContainer.BubbleUpRadiationChanged — the grandparent's `onItemRadiationChanged`
    /// with the parent item and 0.
    #[crate::probe::hit]
    pub fn container_bubble_up_radiation_changed(&mut self, c: ContainerRef, _item: ItemRef, _amount: f32) {
        let Some(p) = self.container(c).parent else { return };
        if let Some(gp) = self.item(p).parent {
            let a = super::delegates::Args { item: Some(p), ..Default::default() };
            self.fire(gp, super::delegates::Event::RadiationChanged, a, true);
        }
    }
}
