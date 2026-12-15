//! `Item` methods that walk its container tree or fan out to its item mods.

use super::{ContainerRef, Effect, ItemGraph, ItemRef};

/// `Server.itemdespawn_quick`, `Server.itemdespawn`, `Server.itemdespawn_container_max_multiplier`
/// (a vector takes them from the bench's convars: `vector::arg`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DespawnVars {
    pub quick: f32,
    pub base: f32,
    pub max_mult: i32,
}

#[crate::probe::methods]
impl ItemGraph {
    /// port: Item.MarkDirty
    #[crate::probe::hit]
    pub fn item_mark_dirty(&mut self, i: ItemRef) {
        self.item_on_changed(i);
        self.item_mut(i).dirty = true;
        if let Some(p) = self.item(i).parent {
            self.container_mark_dirty(p);
        }
        if self.item(i).on_dirty > 0 {
            self.effects.push(Effect::ItemDirty(i));
        }
    }

    /// port: Item.OnChanged
    #[crate::probe::hit]
    pub fn item_on_changed(&mut self, i: ItemRef) {
        for m in 0..self.def(i).mods.len() {
            self.mod_on_changed(i, m);
        }
        if let Some(c) = self.item(i).contents {
            self.container_on_changed(c);
        }
    }

    /// port: Item.OnMovedToWorld
    #[crate::probe::hit]
    pub fn item_on_moved_to_world(&mut self, i: ItemRef) {
        for m in 0..self.def(i).mods.len() {
            self.mod_on_moved_to_world(i, m);
        }
    }

    /// port: Item.OnRemovedFromWorld
    #[crate::probe::hit]
    pub fn item_on_removed_from_world(&mut self, i: ItemRef) {
        for m in 0..self.def(i).mods.len() {
            self.mod_on_removed_from_world(i, m);
        }
    }

    /// port: Item.CollectedForCrafting — `crafter` net id.
    #[crate::probe::hit]
    pub fn item_collected_for_crafting(&mut self, i: ItemRef, crafter: u64) {
        for m in 0..self.def(i).mods.len() {
            self.mod_collected_for_crafting(i, m, crafter);
        }
    }

    /// port: Item.RecalulateParentEntity
    #[crate::probe::hit]
    pub fn item_recalculate_parent_entity(&mut self, i: ItemRef, children: bool) {
        for m in 0..self.def(i).mods.len() {
            self.mod_on_parent_changed(i, m);
        }
        let Some(c) = self.item(i).contents.filter(|_| children) else { return };
        for ch in self.container(c).item_list.clone() {
            self.item_recalculate_parent_entity(ch, false);
        }
    }

    /// port: Item.GetRootContainer — at most 8 hops up; the warning at exactly 8.
    #[crate::probe::hit]
    pub fn item_root_container(&mut self, i: ItemRef) -> Option<ContainerRef> {
        let mut c = self.item(i).parent;
        let mut num = 0;
        while let Some(cur) = c
            && num <= 8
            && let Some(gp) = self.container(cur).parent.and_then(|p| self.item(p).parent)
        {
            c = Some(gp);
            num += 1;
        }
        if num == 8 {
            self.effects.push(Effect::Log("GetRootContainer failed with 8 iterations".into()));
        }
        c
    }

    /// port: Item.IsChildContainer
    #[crate::probe::hit]
    pub fn item_is_child_container(&self, i: ItemRef, c: ContainerRef) -> bool {
        let Some(contents) = self.item(i).contents else { return false };
        contents == c || self.container(contents).item_list.iter().any(|&ch| self.item_is_child_container(ch, c))
    }

    /// port: Item.GetItemVolume — a filled backpack takes its `ItemModBackpack` volume.
    #[crate::probe::hit]
    pub fn item_volume(&self, i: ItemRef) -> i32 {
        if self.item_is_backpack(i)
            && self.item_child_item_count(i) > 0
            && let Some(v) = self.def(i).mods.iter().find_map(|m| m.kind.backpack_volume())
        {
            return v;
        }
        self.def(i).volume
    }

    /// port: Item.GetDespawnDuration
    #[crate::probe::hit]
    pub fn item_despawn_duration(&self, i: ItemRef, d: DespawnVars) -> f32 {
        let DespawnVars { quick, base, max_mult } = d;
        if self.def(i).quick_despawn {
            return quick;
        }
        let num: i32 = self
            .item(i)
            .contents
            .map_or(0, |c| self.container(c).item_list.iter().map(|&ch| self.item_despawn_multiplier(ch)).sum());
        self.item_despawn_multiplier(i).max(num).min(max_mult) as f32 * base
    }

    /// port: Item.OnCycle
    #[crate::probe::hit]
    pub fn item_on_cycle(&mut self, i: ItemRef, delta: f32) {
        for k in 0..self.item(i).on_cycle.len() {
            match self.item(i).on_cycle[k] {
                super::CycleHandler::Cooking => self.effects.push(Effect::CycleCooking { item: i, delta }),
                super::CycleHandler::Cycle { .. } => self.cycle_closure(i, k, delta),
            }
        }
    }

    /// port: ItemContainer.OnCycle — valid items of `itemsWithOnCycle`.
    #[crate::probe::hit]
    pub fn container_on_cycle(&mut self, c: ContainerRef, delta: f32) {
        let Some(items) = self.container(c).items_with_on_cycle.clone() else { return };
        for i in items {
            if self.item_is_valid(i) {
                self.item_on_cycle(i, delta);
            }
        }
    }
}
