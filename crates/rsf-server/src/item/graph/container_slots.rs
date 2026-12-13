//! `ItemContainer` slots: insert, remove, clear, accept rules, init and pooling.

use super::container_flags::{CONTENTS_GENERIC, cflag};
use super::delegates::{Args, Event, Handler};
use super::{ContainerRef, Effect, GContainer, ItemGraph, ItemRef};

/// `ItemContainer.CanAcceptResult`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanAccept {
    CanAccept,
    CannotAccept,
    CannotAcceptRightNow,
}

impl crate::probe::ProbeArg for CanAccept {
    fn probe_v(&self) -> crate::probe::V {
        crate::probe::V::Int(*self as i64)
    }
}

#[crate::probe::methods]
impl ItemGraph {
    /// port: ItemContainer.ServerInitialize — `parent` = the owning item.
    #[crate::probe::hit]
    pub fn container_server_initialize(&mut self, c: ContainerRef, parent: Option<ItemRef>, capacity: i32) {
        let ct = self.container_mut(c);
        ct.parent = parent;
        ct.capacity = capacity;
        ct.uid = 0;
        ct.is_server = true;
        if ct.allowed_contents == 0 {
            ct.allowed_contents = CONTENTS_GENERIC;
        }
        self.subscribe(c, Event::RadiationChanged, Handler::BubbleUpRadiation);
        self.container_mark_dirty(c);
    }

    /// port: ItemContainer.IsFull — `partial`: a full container still has room on a partial stack.
    #[crate::probe::hit]
    pub fn container_is_full(&self, c: ContainerRef, partial: bool) -> bool {
        let ct = self.container(c);
        if !partial {
            return ct.item_list.len() as i32 >= ct.capacity;
        }
        if (ct.item_list.len() as i32) < ct.capacity {
            return false;
        }
        !ct.item_list.iter().any(|&i| self.item_is_valid(i) && self.item(i).amount < self.item_max_stackable(i))
    }

    /// port: ItemContainer.CanAccept
    #[crate::probe::hit]
    pub fn container_can_accept(&self, c: ContainerRef, _item: ItemRef) -> bool {
        !self.container_is_full(c, false)
    }

    /// port: ItemContainer.SlotTaken — `reserved` = an external `slotIsReserved` answer.
    #[crate::probe::hit]
    pub fn container_slot_taken(&mut self, c: ContainerRef, item: ItemRef, slot: i32, reserved: bool) -> bool {
        let a = Args { item: Some(item), slot, ..Default::default() };
        if self.fire(c, Event::SlotIsReserved, a, reserved) == Some(true) {
            return true;
        }
        self.container_get_slot(c, slot).is_some()
    }

    /// port: ItemContainer.FindPosition — the wanted slot when free, else the first free one.
    #[crate::probe::hit]
    pub fn container_find_position(&mut self, c: ContainerRef, item: ItemRef) -> bool {
        let position = self.item(item).position;
        self.item_mut(item).position = -1;
        if position >= 0 && !self.container_slot_taken(c, item, position, false) {
            self.item_mut(item).position = position;
            return true;
        }
        for s in 0..self.container(c).capacity {
            if !self.container_slot_taken(c, item, s, false) {
                self.item_mut(item).position = s;
                return true;
            }
        }
        false
    }

    /// port: ItemContainer.Insert — a failed FindPosition leaves the item listed and parented.
    #[crate::probe::hit]
    pub fn container_insert(&mut self, c: ContainerRef, item: ItemRef, source: u64) -> bool {
        if self.container(c).item_list.contains(&item) || self.container_is_full(c, false) {
            return false;
        }
        self.container_mut(c).item_list.push(item);
        self.item_mut(item).parent = Some(c);
        if !self.container_find_position(c, item) {
            return false;
        }
        self.container_mark_dirty(c);
        let a = Args { item: Some(item), added: true, player: source, ..Default::default() };
        self.fire(c, Event::AddedRemoved, a, true);
        if self.item_has_on_cycle(item) {
            let list = self.container_mut(c).items_with_on_cycle.get_or_insert_with(Vec::new);
            if !list.contains(&item) {
                list.push(item);
            }
        }
        if let Some(gp) = self.container(c).parent.and_then(|p| self.item(p).parent) {
            self.fire(gp, Event::ContentsChanged, a, true);
        }
        true
    }

    /// port: ItemContainer.Remove
    #[crate::probe::hit]
    pub fn container_remove(&mut self, c: ContainerRef, item: ItemRef, source: u64) -> bool {
        let Some(at) = self.container(c).item_list.iter().position(|&i| i == item) else { return false };
        let a = Args { item: Some(item), player: source, ..Default::default() };
        self.fire(c, Event::PreRemove, a, true);
        self.container_mut(c).item_list.remove(at);
        self.item_mut(item).parent = None;
        let parent = self.container(c).parent;
        self.fire(c, Event::ParentChanged, Args { item: parent, ..a }, true);
        self.fire(c, Event::AddedRemoved, a, true);
        if self.item_has_on_cycle(item) {
            let ct = self.container_mut(c);
            if let Some(l) = ct.items_with_on_cycle.as_mut() {
                l.retain(|&i| i != item);
                if l.is_empty() {
                    ct.items_with_on_cycle = None;
                }
            }
        }
        if let Some(gp) = parent.and_then(|p| self.item(p).parent) {
            self.fire(gp, Event::ContentsChanged, a, true);
        }
        self.container_mark_dirty(c);
        true
    }

    /// port: ItemContainer.Clear — every item unparented and removed.
    #[crate::probe::hit]
    pub fn container_clear(&mut self, c: ContainerRef) {
        if self.container(c).item_list.is_empty() {
            return;
        }
        for item in self.container(c).item_list.clone() {
            let a = Args { item: Some(item), ..Default::default() };
            self.fire(c, Event::PreRemove, a, true);
            self.item_mut(item).parent = None;
            self.item_remove(item, 0.0);
            self.fire(c, Event::AddedRemoved, a, true);
            if let Some(gp) = self.container(c).parent.and_then(|p| self.item(p).parent) {
                self.fire(gp, Event::ContentsChanged, a, true);
            }
        }
        let ct = self.container_mut(c);
        ct.item_list.clear();
        ct.items_with_on_cycle = None;
        self.container_mark_dirty(c);
    }

    /// port: ItemContainer.Kill
    #[crate::probe::hit]
    pub fn container_kill(&mut self, c: ContainerRef) {
        let ct = self.container_mut(c);
        ct.parent = None;
        let keep = [Event::RadiationChanged, Event::AddedToStack, Event::RemovedFromStack, Event::ParentChanged];
        ct.subs.retain(|s| keep.contains(&s.event));
        if ct.uid != 0 {
            let uid = std::mem::take(&mut ct.uid);
            self.effects.push(Effect::ReturnUid(uid));
        }
        self.container_clear(c);
    }

    /// port: ItemContainer.Facepunch.Pool.IPooled.EnterPool — reset; a valid uid returned first.
    #[crate::probe::hit]
    pub fn container_enter_pool(&mut self, c: ContainerRef) {
        let uid = self.container(c).uid;
        if uid != 0 {
            self.effects.push(Effect::ReturnUid(uid));
        }
        let list = std::mem::take(&mut self.container_mut(c).item_list);
        *self.container_mut(c) = GContainer { capacity: 2, temperature: 15.0, item_list: list, ..Default::default() };
        self.container_clear(c);
        self.container_mut(c).dirty = false;
    }

    /// port: ItemContainer.Facepunch.Pool.IPooled.LeavePool — empty in vanilla.
    #[crate::probe::hit]
    pub fn container_leave_pool(&mut self, _c: ContainerRef) {}

    /// port: ItemContainer.SetLocked
    #[crate::probe::hit]
    pub fn container_set_locked(&mut self, c: ContainerRef, locked: bool, sub_items: bool) {
        self.container_set_flag(c, cflag::IS_LOCKED, locked);
        if sub_items {
            for i in self.container(c).item_list.clone() {
                if let Some(ch) = self.item(i).contents {
                    self.container_set_locked(ch, locked, false);
                }
            }
        }
        self.container_mark_dirty(c);
    }

    /// port: ItemContainer.CanAcceptItem — `callback` = an external `canAcceptItem` answer; None
    /// (a vector: vanilla records no delegate) accepts.
    #[crate::probe::hit]
    pub fn container_can_accept_item(&mut self, c: ContainerRef, player: u64, item: ItemRef, target: i32, callback: Option<bool>) -> CanAccept {
        let a = Args { item: Some(item), player, slot: target, ..Default::default() };
        if self.fire(c, Event::CanAcceptItem, a, callback.unwrap_or(true)) == Some(false) {
            return CanAccept::CannotAccept;
        }
        let (ct, def) = (self.container(c), self.def(item));
        if ct.is_server && !ct.available_slots.is_empty() {
            if def.occupy_slots == 0 || def.occupy_slots == ITEM_SLOT_NONE || self.item_is_broken(item) {
                return CanAccept::CannotAccept;
            }
            let num = ct.available_slots.iter().fold(0, |n, s| n | s);
            if num as u32 & def.occupy_slots as u32 != def.occupy_slots as u32 {
                return CanAccept::CannotAcceptRightNow;
            }
        }
        if ct.allowed_contents & def.item_type != def.item_type
            || self.container_has_limited_allowed_items(c)
                && !ct.only_allowed_items.as_ref().is_some_and(|a| a.contains(&def.itemid))
            || ct.blocked_items.as_ref().is_some_and(|b| b.binary_search(&def.itemid).is_ok())
            || self.item_volume(item) > ct.container_volume
        {
            return CanAccept::CannotAccept;
        }
        CanAccept::CanAccept
    }

    /// port: Item.get_isBroken
    #[crate::probe::hit]
    pub fn item_is_broken(&self, i: ItemRef) -> bool {
        self.item_has_condition(i) && self.item(i).condition <= 0.0
    }
}

/// `ItemSlot.None`.
pub const ITEM_SLOT_NONE: i32 = 1;
