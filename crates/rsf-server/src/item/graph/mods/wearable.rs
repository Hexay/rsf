//! ItemModWearable protection/occupation and ItemModContainerArmorSlot.

use super::super::delegates::{Event, Handler};
use super::super::{ItemGraph, ItemRef};
use super::ItemModKind;

/// `ItemModWearable`'s fields the server reads.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wearable {
    /// `protectionProperties.amounts` (`None`: null).
    pub protection: Option<Vec<f32>>,
    /// `targetWearable`'s `(occupationOver, occupationUnder)`; `None`: no valid prefab/Wearable.
    pub target: Option<(i32, i32)>,
}

/// port: ProtectionProperties.Add(ProtectionProperties,Single)
#[crate::probe::hit]
pub fn protection_add(amounts: &mut [f32], other: &[f32], scale: f32) {
    for i in 0..other.len().min(amounts.len()) {
        amounts[i] += other[i] * scale;
    }
}

impl Wearable {
    /// port: ItemModWearable.get_targetWearable
    #[crate::probe::hit]
    pub fn target_wearable(&self) -> Option<(i32, i32)> {
        self.target
    }

    /// port: ItemModWearable.CanExistWith — `other` null: true. TODO(exact): a null
    /// targetWearable throws in vanilla.
    #[crate::probe::hit]
    pub fn can_exist_with(&self, other: Option<&Wearable>) -> bool {
        let Some(o) = other else { return true };
        let (Some((ao, au)), Some((bo, bu))) = (self.target_wearable(), o.target_wearable()) else { return true };
        ao & bo == 0 && au & bu == 0
    }
}

#[crate::probe::methods]
impl ItemGraph {
    /// port: ItemModWearable.CollectProtection — its own properties scaled by condition, then a
    /// sibling ItemModContainerArmorSlot's inserts.
    #[crate::probe::hit]
    pub fn wearable_collect_protection(&self, i: ItemRef, m: usize, protection: &mut [f32], multiplier: f32) {
        let ItemModKind::Wearable(w) = self.mod_kind(i, m) else { return };
        if let Some(p) = &w.protection {
            // port: ItemModWearable.ConditionProtectionScale
            let scale = if self.item_is_broken(i) { 0.25 } else { 1.0 };
            protection_add(protection, p, scale * multiplier);
        }
        let armor = self.mod_siblings(i, m).into_iter().any(|s| matches!(self.mod_kind(i, s), ItemModKind::ContainerArmorSlot { .. }));
        if armor {
            self.armor_slot_collect_protection(i, protection, multiplier);
        }
    }

    /// port: ItemModContainerArmorSlot.CollectProtection
    #[crate::probe::hit]
    pub fn armor_slot_collect_protection(&self, i: ItemRef, protection: &mut [f32], multiplier: f32) {
        let Some(c) = self.item(i).contents else { return };
        for &ch in &self.container(c).item_list {
            if let Some((_, Some(p))) = &self.def(ch).armor_insert {
                protection_add(protection, p, multiplier);
            }
        }
    }

    /// port: ItemModContainerArmorSlot.TotalSpeedReduction
    #[crate::probe::hit]
    pub fn armor_slot_total_speed_reduction(&self, i: ItemRef) -> f32 {
        let Some(c) = self.item(i).contents else { return 0.0 };
        self.container(c)
            .item_list
            .iter()
            .filter_map(|&ch| self.def(ch).armor_insert.as_ref().map(|a| a.0))
            .fold(0.0, |n, s| n + s)
    }

    /// port: ItemModContainerArmorSlot.CanAcceptArmorItem
    #[crate::probe::hit]
    pub fn armor_slot_can_accept_armor_item(&self, item: ItemRef) -> bool {
        self.def(item).armor_insert.is_some()
    }

    /// port: ItemModContainerArmorSlot.OnItemCreated — `capacity`: the component's current one.
    #[crate::probe::hit]
    pub fn armor_slot_on_item_created(&mut self, i: ItemRef, capacity: i32) {
        if capacity > 0
            && let Some(c) = self.item(i).contents
        {
            self.assign(c, Event::CanAcceptItem, Handler::AcceptArmor);
        }
    }

    /// port: ItemModContainerArmorSlot.OnVirginItem — server only; GetRandomSlotCount's roll is
    /// the next `random` draw.
    #[crate::probe::hit]
    pub fn armor_slot_on_virgin_item(&mut self, i: ItemRef, m: usize, player: u64) {
        if !self.item(i).is_server {
            return;
        }
        if let ItemModKind::ContainerArmorSlot { base, .. } = self.mod_kind(i, m).clone() {
            self.mod_container_on_virgin_item(i, &base);
        }
        self.armor_slot_create_for_player(i, m, player);
    }

    /// port: ItemModContainerArmorSlot.CreateForPlayer — with a player, `Random.Range(0, 1 − q)`
    /// is the next `random` draw.
    #[crate::probe::hit]
    pub fn armor_slot_create_for_player(&mut self, i: ItemRef, m: usize, player: u64) {
        let ItemModKind::ContainerArmorSlot { min_slots, max_slots, crafted_items_only, .. } = *self.mod_kind(i, m) else {
            return;
        };
        let state = self.entity_ref(player).and_then(|p| self.entities[&p].player);
        if state.is_none() && crafted_items_only {
            return;
        }
        let cap = match state {
            Some(p) => {
                let q = super::super::mathf_clamp(p.crafting_quality, 0.0, 1.0);
                let roll = self.random.pop_front().unwrap_or(0.0);
                crate::item::contents::armor_slot_count(roll, q, min_slots, max_slots)
            }
            None => 0,
        };
        self.armor_slot_create_at_capacity(i, m, cap);
    }

    /// port: ItemModContainerArmorSlot.CreateAtCapacity — overwrites the shared component's
    /// `capacity` first.
    #[crate::probe::hit]
    pub fn armor_slot_create_at_capacity(&mut self, i: ItemRef, m: usize, cap: i32) {
        let itemid = self.item(i).itemid;
        if let Some(ItemModKind::ContainerArmorSlot { base, .. }) = self.defs.get_mut(&itemid).map(|d| &mut d.mods[m].kind) {
            base.capacity = cap;
        }
        if cap != 0 {
            self.mod_container_create_contents(i, m, Some(cap));
            if let Some(c) = self.item(i).contents {
                self.assign(c, Event::CanAcceptItem, Handler::AcceptArmor);
            }
        }
    }
}
