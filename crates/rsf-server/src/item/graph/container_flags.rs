//! `ItemContainer` flags, allowed items, slots and simple accessors.

use super::delegates::{Args, Event};
use super::{ContainerRef, Effect, ItemGraph};

/// `ItemContainer.Flag`.
pub mod cflag {
    pub const IS_PLAYER: i32 = 1;
    pub const CLOTHING: i32 = 2;
    pub const BELT: i32 = 4;
    pub const SINGLE_TYPE: i32 = 8;
    pub const IS_LOCKED: i32 = 0x10;
    pub const SHOW_SLOTS_ON_ICON: i32 = 0x20;
    pub const NO_BROKEN_ITEMS: i32 = 0x40;
    pub const NO_ITEM_INPUT: i32 = 0x80;
    pub const CONTENTS_HIDDEN: i32 = 0x100;
    pub const IS_ARMOR: i32 = 0x200;
    pub const DROPPED_ITEM_CONTAINER: i32 = 0x400;
}

/// `ItemContainer.ContentsType.Generic`.
pub const CONTENTS_GENERIC: i32 = 1;

#[crate::probe::methods]
impl ItemGraph {
    /// port: ItemContainer.HasFlag
    #[crate::probe::hit]
    pub fn container_has_flag(&self, c: ContainerRef, f: i32) -> bool {
        self.container(c).flags & f == f
    }

    /// port: ItemContainer.SetFlag
    #[crate::probe::hit]
    pub fn container_set_flag(&mut self, c: ContainerRef, f: i32, b: bool) {
        let ct = self.container_mut(c);
        if b {
            ct.flags |= f;
        } else {
            ct.flags &= !f;
        }
    }

    /// port: ItemContainer.IsLocked
    #[crate::probe::hit]
    pub fn container_is_locked(&self, c: ContainerRef) -> bool {
        self.container_has_flag(c, cflag::IS_LOCKED)
    }

    /// port: ItemContainer.get_HasLimitedAllowedItems
    #[crate::probe::hit]
    pub fn container_has_limited_allowed_items(&self, c: ContainerRef) -> bool {
        self.container(c).only_allowed_items.as_ref().is_some_and(|a| !a.is_empty())
    }

    /// port: ItemContainer.get_HasAvailableSlotsDefined
    #[crate::probe::hit]
    pub fn container_has_available_slots_defined(&self, c: ContainerRef) -> bool {
        !self.container(c).available_slots.is_empty()
    }

    /// port: ItemContainer.UpdateAvailableSlots
    #[crate::probe::hit]
    pub fn container_update_available_slots(&mut self, c: ContainerRef, slots: Option<&[i32]>) {
        let ct = self.container_mut(c);
        ct.available_slots.clear();
        if let Some(s) = slots {
            ct.available_slots.extend_from_slice(s);
        }
    }

    /// port: ItemContainer.SetOnlyAllowedItem
    #[crate::probe::hit]
    pub fn container_set_only_allowed_item(&mut self, c: ContainerRef, def: Option<i32>) {
        self.container_set_only_allowed_items(c, &[def]);
    }

    /// port: ItemContainer.SetOnlyAllowedItems(ItemDefinition[]) — null entries dropped.
    #[crate::probe::hit]
    pub fn container_set_only_allowed_items(&mut self, c: ContainerRef, defs: &[Option<i32>]) {
        self.container_mut(c).only_allowed_items = Some(defs.iter().flatten().copied().collect());
    }

    /// port: ItemContainer.SetOnlyAllowedItems(ItemDefinition[],ItemDefinition[]) — both arrays
    /// concatenated, nulls dropped.
    #[crate::probe::hit]
    pub fn container_set_only_allowed_items2(&mut self, c: ContainerRef, base: &[Option<i32>], additional: &[Option<i32>]) {
        let all = base.iter().chain(additional).flatten().copied().collect();
        self.container_mut(c).only_allowed_items = Some(all);
    }

    /// port: ItemContainer.SetBlacklist — a null or empty array leaves the old set.
    #[crate::probe::hit]
    pub fn container_set_blacklist(&mut self, c: ContainerRef, defs: Option<&[i32]>) {
        if let Some(d) = defs.filter(|d| !d.is_empty()) {
            let mut set = d.to_vec();
            set.sort_unstable();
            set.dedup();
            self.container_mut(c).blocked_items = Some(set);
        }
    }

    /// port: ItemContainer.GetOwnerPlayer
    #[crate::probe::hit]
    pub fn container_owner_player(&self, c: ContainerRef) -> Option<u64> {
        self.entity_ref(self.container(c).player_owner)
    }

    /// port: ItemContainer.GiveUID — `uid` = `Net.sv.TakeUID()`.
    #[crate::probe::hit]
    pub fn container_give_uid(&mut self, c: ContainerRef, uid: u64) {
        debug_assert!(self.container(c).uid == 0, "Calling GiveUID - but already has a uid!");
        self.container_mut(c).uid = uid;
    }

    /// port: ItemContainer.GetRadioactiveMaterialInContainer
    #[crate::probe::hit]
    pub fn container_radioactive_material(&self, c: ContainerRef) -> f32 {
        self.container(c).item_list.iter().fold(0.0f32, |n, &i| n + self.item(i).radioactivity)
    }

    /// port: ItemContainer.ContainerMaxStackSize
    #[crate::probe::hit]
    pub fn container_max_stack_size(&self, c: ContainerRef) -> i32 {
        let m = self.container(c).max_stack_size;
        if m <= 0 { i32::MAX } else { m }
    }

    /// port: ItemContainer.GetTemperature
    #[crate::probe::hit]
    pub fn container_temperature(&self, c: ContainerRef, _slot: i32) -> f32 {
        let ct = self.container(c);
        match self.entity_ref(ct.entity_owner).map(|e| self.entities[&e]) {
            Some(e) if e.kind == super::EntityKind::Oven => e.temperature,
            _ => ct.temperature,
        }
    }

    /// port: ItemContainer.MarkDirty
    #[crate::probe::hit]
    pub fn container_mark_dirty(&mut self, c: ContainerRef) {
        let ct = self.container_mut(c);
        ct.dirty = true;
        let (eo, po, parent) = (ct.entity_owner, ct.player_owner, ct.parent);
        if let Some(e) = self.entity_ref(eo) {
            self.effects.push(Effect::InvalidateNetworkCache(e));
        }
        if let Some(p) = self.entity_ref(po) {
            self.effects.push(Effect::InvalidateNetworkCache(p));
        }
        if let Some(p) = parent {
            self.item_mark_dirty(p);
        }
        self.fire(c, Event::Dirty, Args::default(), true);
    }
}
