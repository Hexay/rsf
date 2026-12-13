//! `Item` creation, pooling and ownership transfer.

use super::item_flags::flag;
use super::{GItem, ItemGraph, ItemRef};

#[crate::probe::methods]
impl ItemGraph {
    /// port: Item.Initialize — `uid` = `Net.sv.TakeUID()`; `template` = the definition itemid
    /// (null: `None`); `stackable_ownership` = `Inventory.stackable_item_ownership`.
    #[crate::probe::hit]
    pub fn item_initialize(&mut self, i: ItemRef, template: Option<i32>, uid: u64, stackable_ownership: bool) {
        self.item_mut(i).uid = uid;
        let num = self.def(i).condition.max;
        self.item_set_max_condition(i, num);
        self.item_set_condition(i, num);
        self.item_set_radioactivity(i, template);
        self.item_initialize_ownership(i, stackable_ownership);
        self.item_on_item_created(i);
    }

    /// port: Item.SetRadioactivity
    #[crate::probe::hit]
    pub fn item_set_radioactivity(&mut self, i: ItemRef, template: Option<i32>) {
        let Some(t) = template else { return };
        let r = self.defs[&t].base_radioactivity;
        self.item_mut(i).radioactivity = r;
        if r > 0.0 {
            self.item_set_flag(i, flag::RADIOACTIVE, true);
        }
    }

    /// port: Item.InitializeItemOwnership
    #[crate::probe::hit]
    pub fn item_initialize_ownership(&mut self, i: ItemRef, stackable_ownership: bool) {
        if self.def(i).supports_item_ownership(stackable_ownership) && self.item(i).ownership.is_none() {
            self.item_mut(i).ownership = Some(Vec::new());
        }
    }

    /// port: Item.OnItemCreated — clears `onCycle`, then every mod's `OnItemCreated`.
    #[crate::probe::hit]
    pub fn item_on_item_created(&mut self, i: ItemRef) {
        self.item_mut(i).on_cycle.clear();
        for m in 0..self.def(i).mods.len() {
            self.mod_on_item_created(i, m);
        }
    }

    /// port: Item.OnVirginSpawn — `player` = `creatingPlayer` net id (0: null).
    #[crate::probe::hit]
    pub fn item_on_virgin_spawn(&mut self, i: ItemRef, player: u64) {
        for m in 0..self.def(i).mods.len() {
            self.mod_on_virgin_item(i, m, player);
        }
    }

    /// port: Item.Facepunch.Pool.IPooled.EnterPool — every field reset; `contents` freed to its
    /// pool (`ItemContainer.EnterPool`).
    #[crate::probe::hit]
    pub fn item_enter_pool(&mut self, i: ItemRef) {
        if let Some(c) = self.item(i).contents {
            self.container_enter_pool(c);
            self.containers[c.0 as usize] = None;
        }
        *self.item_mut(i) = GItem { amount: 1, max_condition: 100.0, ..Default::default() };
    }

    /// port: Item.Facepunch.Pool.IPooled.LeavePool — empty in vanilla.
    #[crate::probe::hit]
    pub fn item_leave_pool(&mut self, _i: ItemRef) {}

    /// port: Item.TransferOwnership — newest shares first into `target` (null: dropped); an early
    /// `amount <= 0` return skips the trailing MarkDirty.
    #[crate::probe::hit]
    pub fn item_transfer_ownership(&mut self, i: ItemRef, target: Option<ItemRef>, mut amount: i32) {
        let mut shares = self.item_mut(i).ownership.take().unwrap_or_default();
        let mut num = shares.len();
        while num > 0 {
            num -= 1;
            if amount <= 0 {
                self.item_mut(i).ownership = Some(shares);
                return;
            }
            let n = shares[num].amount.min(amount);
            if let Some(t) = target {
                let (u, r) = (shares[num].username.clone(), shares[num].reason.clone());
                self.graph_add_ownership(t, &u, &r, n);
            }
            amount -= n;
            shares[num].amount -= n;
            if shares[num].amount == 0 {
                shares.remove(num);
            }
        }
        self.item_mut(i).ownership = Some(shares);
        self.item_mark_dirty(i);
    }

    /// `Item.AddItemOwnership(string,string,int)` (ported as `item::Item::add_ownership`).
    fn graph_add_ownership(&mut self, i: ItemRef, username: &str, reason: &str, mut amount: i32) {
        let Some(shares) = self.item_mut(i).ownership.as_mut() else { return };
        if let Some(s) = shares.iter_mut().find(|s| s.username == username && s.reason == reason) {
            s.amount += amount;
            amount = 0;
        }
        if amount > 0 {
            shares.push(super::super::Ownership { username: username.into(), reason: reason.into(), amount });
        }
    }
}
