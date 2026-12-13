//! ItemModContainer and its subclasses ItemModContainerArmorSlot and ItemModBaitContainer, plus
//! ItemModBackpack's accept rule.

use super::super::container_flags::CONTENTS_GENERIC;
use super::super::delegates::{Event, Handler};
use super::super::{Effect, EntityKind, GContainer, ItemGraph, ItemRef};
use super::{ContainerMod, ItemModKind};

#[crate::probe::methods]
impl ItemGraph {
    fn container_mod(&self, i: ItemRef, m: usize) -> ContainerMod {
        self.mod_kind(i, m).container().cloned().unwrap_or_default()
    }

    /// `ForceAcceptItemCheck` (true for ItemModBaitContainer).
    fn force_accept_item_check(&self, i: ItemRef, m: usize) -> bool {
        matches!(self.mod_kind(i, m), ItemModKind::BaitContainer(_))
    }

    /// The `canAcceptItem` handler a container mod installs.
    fn accept_handler(&self, i: ItemRef, m: usize) -> Handler {
        match self.mod_kind(i, m) {
            ItemModKind::BaitContainer(_) => Handler::AcceptBait,
            _ => Handler::AcceptWhitelist { itemid: self.item(i).itemid, mod_index: m },
        }
    }

    /// port: ItemModContainer.OnItemCreated
    #[crate::probe::hit]
    pub fn mod_container_on_item_created(&mut self, i: ItemRef, m: usize) {
        self.mod_container_create_contents(i, m, None);
    }

    /// port: ItemModContainer.CreateContents — `capacity`: ArmorSlot's overwritten component
    /// capacity (`None`: the serialized one). `GiveUID` takes `uids`' next id.
    #[crate::probe::hit]
    pub fn mod_container_create_contents(&mut self, i: ItemRef, m: usize, capacity: Option<i32>) {
        let cm = self.container_mod(i, m);
        let capacity = capacity.unwrap_or(cm.capacity);
        if !self.item(i).is_server || capacity <= 0 {
            return;
        }
        let whitelist = !cm.valid_item_whitelist.is_empty();
        if let Some(c) = self.item(i).contents {
            if whitelist {
                let h = self.accept_handler(i, m);
                self.assign(c, Event::CanAcceptItem, h);
            }
            return;
        }
        let allowed = if cm.only_allowed_contents == 0 { CONTENTS_GENERIC } else { cm.only_allowed_contents };
        let c = self.add_container(GContainer {
            flags: cm.container_flags,
            allowed_contents: allowed,
            capacity: 2,
            temperature: 15.0,
            ..Default::default()
        });
        self.item_mut(i).contents = Some(c);
        self.mod_container_set_allowed_items(i, m, c);
        self.container_update_available_slots(c, Some(&cm.available_slots));
        self.subscribe(c, Event::AddedRemoved, Handler::ModContainerAddedRemoved);
        if whitelist || self.force_accept_item_check(i, m) {
            let h = self.accept_handler(i, m);
            self.assign(c, Event::CanAcceptItem, h);
        }
        self.container_server_initialize(c, Some(i), capacity);
        let ct = self.container_mut(c);
        ct.container_volume = cm.container_volume;
        ct.max_stack_size = cm.max_stack_size;
        let uid = self.uids.pop_front().unwrap_or(0);
        self.container_give_uid(c, uid);
    }

    /// `ItemModContainer.SetAllowedItems` (virtual).
    fn mod_container_set_allowed_items(&mut self, i: ItemRef, m: usize, c: super::super::ContainerRef) {
        if let ItemModKind::BaitContainer(_) = self.mod_kind(i, m) {
            self.bait_container_set_allowed_items(c);
        } else {
            let only = self.container_mod(i, m).only_allowed_item_type;
            self.container_set_only_allowed_item(c, only);
        }
    }

    /// port: ItemModContainer.CanAcceptItem — the whitelist.
    #[crate::probe::hit]
    pub fn mod_container_can_accept_item(&self, itemid: i32, m: usize, item: ItemRef) -> bool {
        let whitelist = self.defs[&itemid].mods[m].kind.container().map(|c| c.valid_item_whitelist.clone());
        whitelist.unwrap_or_default().contains(&self.item(item).itemid)
    }

    /// port: ItemModContainer.OnItemAddedOrRemoved — the parent item's dropped world entity
    /// updates its mass (not while loading a save).
    #[crate::probe::hit]
    pub fn mod_container_on_item_added_or_removed(&mut self, item: ItemRef, _added: bool) {
        if self.loading_save {
            return;
        }
        if let Some(we) = self.item_parent_item(item).and_then(|p| self.item_world_entity(p))
            && self.entity_kind(we) == Some(EntityKind::DroppedItem)
        {
            self.effects.push(Effect::UpdateItemMass(we));
        }
    }

    /// port: ItemModContainer.OnVirginItem — each default content created into the contents.
    #[crate::probe::hit]
    pub fn mod_container_on_virgin_item(&mut self, i: ItemRef, cm: &ContainerMod) {
        for &(itemid, amount) in &cm.default_contents {
            let Some(new) = self.item_manager_create(itemid, crate::math::cast::f32_i32(amount), 0, self.stackable_item_ownership) else { continue };
            // TODO(exact): vanilla throws moving into a null `contents`.
            if let Some(c) = self.item(i).contents {
                self.item_move_to_container(new, c, -1, Default::default());
            }
        }
    }

    /// port: ItemModContainer.CollectedForCrafting — contents into the crafter's main container,
    /// else dropped, last first.
    #[crate::probe::hit]
    pub fn mod_container_collected_for_crafting(&mut self, i: ItemRef, crafter: u64) {
        let Some(c) = self.item(i).contents else { return };
        let main = self.entities.get(&crafter).and_then(|e| e.player).and_then(|p| p.main);
        for &it in self.container(c).item_list.clone().iter().rev() {
            let moved = main.is_some_and(|m| self.item_move_to_container(it, m, -1, Default::default()));
            if !moved {
                // TODO(exact): needs Item.Drop at the crafter's drop position/velocity.
                self.effects.push(Effect::DropFromPlayer { item: it, player: crafter });
            }
        }
    }

    /// port: ItemModContainer.get_ForceAcceptItemCheck
    #[crate::probe::hit]
    pub fn mod_container_force_accept_item_check(&self, i: ItemRef, m: usize) -> bool {
        self.force_accept_item_check(i, m)
    }

    /// port: ItemModBackpack.OnItemCreated
    #[crate::probe::hit]
    pub fn backpack_on_item_created(&mut self, i: ItemRef) {
        if let Some(c) = self.item(i).contents {
            self.subscribe(c, Event::CanAcceptItem, Handler::AcceptBackpack(i));
        }
    }

    /// port: ItemModBackpack.CanAcceptItem — loose or worn.
    #[crate::probe::hit]
    pub fn backpack_can_accept_item(&self, backpack: ItemRef) -> bool {
        match self.item(backpack).parent {
            None => true,
            Some(p) => self.container_has_flag(p, super::super::container_flags::cflag::CLOTHING),
        }
    }

    /// port: ItemModBaitContainer.CanAcceptItem — a compostable with bait value.
    #[crate::probe::hit]
    pub fn bait_container_can_accept_item(&self, item: ItemRef) -> bool {
        self.def(item).compost_bait_value.is_some_and(|b| b > 0.0)
    }

    /// port: ItemModBaitContainer.SetAllowedItems — `FishLookup.BaitItems`.
    #[crate::probe::hit]
    pub fn bait_container_set_allowed_items(&mut self, c: super::super::ContainerRef) {
        // TODO(exact): needs FishLookup.LoadFish (the bait item list).
        let bait: Vec<Option<i32>> = self.bait_items.iter().map(|&b| Some(b)).collect();
        self.container_set_only_allowed_items(c, &bait);
    }
}
