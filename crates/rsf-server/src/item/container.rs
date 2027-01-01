//! `ItemContainer`: slots, accept rules, insert/remove.

use super::Item;
use super::container_flags::{IS_LOCKED, NO_ITEM_INPUT};
use super::graph::container_slots::ITEM_SLOT_NONE;
use crate::truth::ItemDefinitions;
use crate::truth::items::{contents, def_flags};

/// `ItemContainer.BackpackSlotIndex`.
pub const BACKPACK_SLOT: i32 = 7;

/// port: Item.GetItemVolume
#[crate::probe::hit]
pub(super) fn item_volume(defs: &ItemDefinitions, item: &Item) -> i32 {
    let Some(def) = defs.get(item.itemid) else {
        return 0;
    };
    let filled = def.has_flag(def_flags::BACKPACK) && item.contents.as_ref().is_some_and(|c| !c.items.is_empty());
    filled.then(|| def.wear.as_ref()?.backpack_filled_volume).flatten().unwrap_or(def.volume)
}

/// The `canAcceptItem` callback PlayerInventory.ServerInit installs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accept {
    /// `CanStoreInInventory`: always.
    Any,
    /// `CanEquipItem`: not `NotAllowedInBelt`.
    Belt,
    /// `CanWearItem`.
    Wear,
    /// `AutoTurret.CanAcceptItem`: the attached gun's `ammoTypes` (0: none attached).
    Turret { ammo_types: i32 },
    /// `BiofuelGenerator.CanAcceptItem`: the prefab's `wasteItems` (0: none) and lowgradefuel.
    Biofuel { waste: [i32; 2], fuel: i32 },
    /// `IndustrialCrafter.CanAcceptItem`: only blueprints into slots 0–3.
    Crafter,
    /// `Beehive.ItemFilter`: slot 0 `allowedItem`, other slots `allowedItem2`, unslotted any.
    Beehive { slot0: i32, rest: i32 },
    /// `MarketTerminal.ItemFilter`: nothing from another container (an order's goods come by `market::terminal::take_in`).
    Never,
    /// `Workbench.ItemFilter`: only an upgrade item into an upgrade slot (`fixed`: `Static`, none).
    Workbench { level: i32, upgrade_slots: i32, fixed: bool },
    /// `ResearchTable.ItemFilter`: only scrap into slot 1.
    Research { scrap: i32 },
    /// `MixingTable.CanAcceptItem`: an item of `whitelist`, or a bottle of one.
    Mixing,
    /// `RidableHorse.EquipmentItemFilter`; `saddle`: it is not for sale and has none (`horse_loot::refresh_filter`).
    AnimalEquipment { saddle: bool },
    /// `ItemModBackpack.CanAcceptItem` of a backpack no one wears: nothing. Only while a move runs
    /// (`loot::nested::closed_backpack`).
    Closed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ItemContainer {
    pub uid: u64,
    pub capacity: i32,
    pub flags: i32,
    pub allowed_contents: i32,
    /// 0: no container limit (`ContainerMaxStackSize`).
    pub max_stack_size: i32,
    /// `containerVolume`.
    pub volume: i32,
    pub temperature: f32,
    /// `itemList`, in insertion order (it is the save order).
    pub items: Vec<Item>,
    /// `MarkDirty` ran and its owner's caches weren't dropped yet (`entity::contents_dirty`).
    pub dirty: bool,
    /// The rest of vanilla's `dirty`: caches dropped, the inventory or panel send still due.
    pub unsent: bool,
    pub accept: Accept,
    /// `onlyAllowedItems` itemids (`SetOnlyAllowedItem`); empty: any.
    pub allowed_items: Vec<i32>,
    /// `availableSlots` (`ItemSlot` bits): an attachment container's slots.
    pub available_slots: Vec<i32>,
    pub allow_items_to_increase_to_max_stack_size: bool,
    /// An item container's `canAcceptItem` whitelist (`ItemModContainer.validItemWhitelist`).
    pub whitelist: Vec<i32>,
    /// `blockedItems` itemids (`SetBlacklist`).
    pub blacklist: Vec<i32>,
}

impl ItemContainer {
    /// port: ItemContainer.ServerInitialize (+ GiveUID) — generic contents, marked dirty.
    #[crate::probe::hit]
    pub fn server_initialize(
        uid: u64,
        capacity: i32,
        flags: i32,
        volume: i32,
        accept: Accept,
    ) -> Self {
        Self {
            uid,
            capacity,
            flags,
            allowed_contents: contents::GENERIC,
            max_stack_size: 0,
            volume,
            temperature: 15.0,
            items: Vec::new(),
            dirty: true,
            unsent: false,
            accept,
            allowed_items: Vec::new(),
            available_slots: Vec::new(),
            allow_items_to_increase_to_max_stack_size: false,
            whitelist: Vec::new(),
            blacklist: Vec::new(),
        }
    }

    /// port: ItemContainer.IsLocked (no parent item: player containers are top level)
    #[crate::probe::hit]
    pub fn is_locked(&self) -> bool {
        self.flags & IS_LOCKED != 0
    }

    /// port: ItemContainer.PlayerItemInputBlocked
    #[crate::probe::hit]
    pub fn input_blocked(&self) -> bool {
        self.flags & NO_ITEM_INPUT != 0
    }

    /// port: ItemContainer.IsFull(bool) (no partial-stack check)
    #[crate::probe::hit]
    pub fn is_full(&self) -> bool {
        self.items.len() as i32 >= self.capacity
    }

    /// `FindItemByUID` in the own list: an item waiting for DoRemoves isn't found.
    pub fn find(&self, uid: u64) -> Option<usize> {
        self.listed(uid).filter(|&i| self.items[i].is_valid())
    }

    fn listed(&self, uid: u64) -> Option<usize> {
        self.items.iter().position(|i| i.uid == uid)
    }

    /// port: ItemContainer.GetSlot — the index into `items`.
    #[crate::probe::hit]
    pub fn slot(&self, slot: i32) -> Option<usize> {
        if slot == -1 {
            return None;
        }
        self.items.iter().position(|i| i.position == slot)
    }

    /// port: ItemContainer.SlotTaken (no reserved slots on player containers)
    #[crate::probe::hit]
    pub fn slot_taken(&self, slot: i32) -> bool {
        self.slot(slot).is_some()
    }

    /// port: Item.MaxStackable — capped by a container limit.
    #[crate::probe::hit]
    pub fn max_stackable(&self, item: &Item) -> i32 {
        if self.max_stack_size > 0 {
            self.max_stack_size.min(item.stackable)
        } else {
            item.stackable
        }
    }

    /// `amount`, at most `maxStackSize` when the container has one.
    pub fn limit(&self, amount: i32) -> i32 {
        if self.max_stack_size > 0 { amount.min(self.max_stack_size) } else { amount }
    }

    /// port: ItemContainer.CanAcceptItem — the callback and contents type, an item container's
    /// whitelist, `onlyAllowedItems` and `blockedItems`, the attachment slots (`availableSlots`), the item's volume
    /// (only a filled backpack has one).
    #[crate::probe::hit]
    pub fn can_accept_item(&self, defs: &ItemDefinitions, item: &Item, target: i32) -> bool {
        self.can_accept_item_with(defs, item, target, None)
    }

    /// `availableSlots`: an unbroken item all of whose `occupySlots` the container has.
    fn has_slots_for(&self, defs: &ItemDefinitions, item: &Item) -> bool {
        let wanted = defs.get(item.itemid).map_or(0, |d| d.occupy_slots);
        let broken = item.condition.is_some_and(|(c, _)| c <= 0.0);
        let slots = self.available_slots.iter().fold(0, |a, s| a | s);
        self.available_slots.is_empty() || !broken && wanted != 0 && wanted != ITEM_SLOT_NONE && slots & wanted == wanted
    }

    /// `HasAvailableSlotsDefined` and Item.DoItemSlotsConflict.
    pub fn slots_conflict(&self, defs: &ItemDefinitions, a: &Item, b: &Item) -> bool {
        let of = |i: &Item| defs.get(i.itemid).map_or(0, |d| d.occupy_slots);
        !self.available_slots.is_empty() && of(a) & of(b) != 0
    }

    /// As `can_accept_item`; `callback` = a plugin's CanWearItem answer replacing the callback's.
    pub fn can_accept_item_with(&self, defs: &ItemDefinitions, item: &Item, target: i32, callback: Option<bool>) -> bool {
        if self.accept != Accept::Mixing && !self.whitelist.is_empty() && !self.whitelist.contains(&item.itemid)
            || !self.has_slots_for(defs, item)
            || !self.allowed_items.is_empty() && !self.allowed_items.contains(&item.itemid)
            || self.blacklist.contains(&item.itemid)
        {
            return false;
        }
        let Some(def) = defs.get(item.itemid) else {
            return false;
        };
        let callback = callback.unwrap_or_else(|| match self.accept {
            Accept::Any => true,
            Accept::Belt => !def.has_flag(def_flags::NOT_ALLOWED_IN_BELT),
            // port: PlayerInventory.CanWearItem — wearables only; a backpack only in its slot.
            // TODO WearItemCheck's clothing-conflict and parachute/mount rules.
            Accept::Wear => {
                let backpack = def.has_flag(def_flags::BACKPACK);
                def.wearable && (target < 0 || (target == BACKPACK_SLOT) == backpack)
            }
            // port: AutoTurret.CanAcceptItem — an unbroken turret weapon into slot 0; ammo of the
            // attached gun's types into any other slot.
            Accept::Turret { ammo_types } => {
                let broken = item.condition.is_some_and(|(c, _)| c <= 0.0);
                let weapon = def.turret_weapon && !broken && target == 0;
                let ammo = def.category == "Ammunition"
                    && self.slot_taken(0)
                    && def.ammo.as_deref().is_some_and(|a| a.ammo_type & ammo_types != 0)
                    && target != 0;
                weapon || ammo
            }
            Accept::Biofuel { waste, fuel } => rsf_io::biofuel::accepts(&waste, fuel, item.itemid, def.biofuel, target),
            Accept::Crafter => !(0..=3).contains(&target) || item.instance_data.as_ref().is_some_and(|d| d.blueprint_target != 0),
            Accept::Never => false,
            Accept::Beehive { slot0, rest } => match target {
                0 => item.itemid == slot0,
                t if t > 0 => item.itemid == rest,
                _ => true,
            },
            Accept::Workbench { .. } => crate::deployable::farm::workbench_upgrades::item_filter(self, defs, item, target),
            Accept::Closed => false,
            // port: RidableHorse.EquipmentItemFilter — animal gear, one of each slot but `Basic`.
            Accept::AnimalEquipment { saddle } => def.animal_equipment.as_ref().is_some_and(|g| {
                let worn = |i: &Item| defs.get(i.itemid).and_then(|d| d.animal_equipment.as_ref()).is_some_and(|w| w.slot == g.slot);
                (saddle || g.saddle_seats == 0) && (g.slot.is_none() || !self.items.iter().any(worn))
            }),
            Accept::Research { scrap } => target != 1 || item.itemid == scrap,
            Accept::Mixing => self.whitelist.contains(&crate::deployable::farm::mixing_slots::water(item).map_or(item.itemid, |w| w.0)),
        });
        callback && self.allowed_contents & def.item_type == def.item_type && item_volume(defs, item) <= self.volume
    }

    /// port: ItemContainer.Insert — keeps a free requested slot, else the first
    /// free one.
    /// port: ItemContainer.FindPosition
    #[crate::probe::hit]
    pub fn insert(&mut self, mut item: Item) -> Result<(), Item> {
        if self.is_full() || self.listed(item.uid).is_some() {
            return Err(item);
        }
        let wanted = item.position;
        let pos = if wanted >= 0 && !self.slot_taken(wanted) {
            Some(wanted)
        } else {
            (0..self.capacity).find(|&i| !self.slot_taken(i))
        };
        let Some(pos) = pos else {
            return Err(item);
        };
        item.position = pos;
        super::container_log::note(self.uid, &item, true);
        self.items.push(item);
        self.dirty = true;
        Ok(())
    }

    /// port: ItemContainer.Remove — marks dirty; `position` resets (Item.SetParent(null)).
    #[crate::probe::hit]
    pub fn remove(&mut self, uid: u64) -> Option<Item> {
        let i = self.listed(uid)?;
        let mut item = self.items.remove(i);
        item.position = 0;
        self.dirty = true;
        super::container_log::note(self.uid, &item, false);
        Some(item)
    }
}
