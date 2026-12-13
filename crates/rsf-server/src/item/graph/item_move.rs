//! `Item.MoveToContainer`, `CanMoveTo` and `CanStack` over the graph (the old-model port is
//! `item::moves`).

use super::container_flags::cflag;
use super::container_slots::CanAccept;
use super::delegates::{Args, Event};
use super::mods::ItemModKind;
use super::{ContainerRef, ItemGraph, ItemRef};

/// `MoveToContainer`'s optional arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveOpts {
    pub allow_stack: bool,
    pub ignore_stack_limit: bool,
    /// `sourcePlayer` net id (0: null).
    pub source: u64,
    pub allow_swap: bool,
}

impl Default for MoveOpts {
    fn default() -> Self {
        Self { allow_stack: true, ignore_stack_limit: false, source: 0, allow_swap: true }
    }
}

#[crate::probe::methods]
impl ItemGraph {
    fn wearable_of(&self, i: ItemRef) -> Option<super::mods::wearable::Wearable> {
        self.def(i).mods.iter().find_map(|m| match &m.kind {
            ItemModKind::Wearable(w) if m.object == 0 => Some(w.clone()),
            _ => None,
        })
    }

    /// port: Item.CanMoveTo — the container's external `canAcceptItem` answers true.
    #[crate::probe::hit]
    pub fn item_can_move_to(&mut self, i: ItemRef, player: u64, c: ContainerRef, target: i32) -> bool {
        if self.item_is_child_container(i, c)
            || self.container_can_accept_item(c, player, i, target, None) != CanAccept::CanAccept
            || target >= self.container(c).capacity
        {
            return false;
        }
        !(self.item(i).parent == Some(c) && target == self.item(i).position)
    }

    /// port: Item.CanStack — `self` = `i`, the argument `b`.
    #[crate::probe::hit]
    pub fn item_can_stack(&self, i: ItemRef, b: ItemRef) -> bool {
        let (a_it, b_it, a_def, b_def) = (self.item(i), self.item(b), self.def(i), self.def(b));
        let data_int = |x: &super::GItem| x.instance_data.as_ref().map_or(-1, |d| d.data_int);
        let sub_sign = |x: &super::GItem, d: &super::GDef| x.instance_data.as_ref().is_some_and(|d| d.sub_entity.0 != 0) && d.sign;
        !(b == i
            || self.item_max_stackable(i) <= 1
            || b_def.stackable <= 1
            || b_def.itemid != a_def.itemid
            || self.item_has_condition(i) && a_it.condition != b_def.condition.max
            || self.item_has_condition(b) && b_it.condition != b_def.condition.max
            || !self.item_is_valid(i)
            || self.item_is_blueprint(i) && self.item_blueprint_target(i) != self.item_blueprint_target(b)
            || b_it.skin != a_it.skin
            || (b_it.name.as_deref().is_some_and(|n| !n.is_empty()) || a_it.name.as_deref().is_some_and(|n| !n.is_empty()))
                && b_it.name != a_it.name
            || b_it.icon_image_id != a_it.icon_image_id
            || (b_def.genetics || a_def.genetics) && data_int(b_it) != data_int(a_it)
            || b_it.instance_data.is_some()
                && a_it.instance_data.is_some()
                && (self.item_is_on(b) != self.item_is_on(i) || data_int(b_it) != data_int(a_it) && b_def.workbench_level == 3)
            || sub_sign(a_it, a_def)
            || sub_sign(b_it, b_def)
            || self.item_block_stack_food(b, i, self.food_stack_convars.0, self.food_stack_convars.1))
    }

    /// port: Item.MoveToContainer — `true` when the item moved, stacked or swapped.
    #[crate::probe::hit]
    pub fn item_move_to_container(&mut self, i: ItemRef, nc: ContainerRef, mut target: i32, o: MoveOpts) -> bool {
        let owner = self.container(nc).player_owner;
        if self.entity_ref(owner).and_then(|p| self.entities[&p].player).is_some_and(|p| p.dead) && self.item(i).parent.is_some() {
            return false;
        }
        let auto = target == -1;
        let old_parent = self.item(i).parent;
        if target == -1 {
            if o.allow_stack && self.def(i).stackable > 1 {
                let mut found = Vec::new();
                self.container_find_items_by_itemid(nc, self.item(i).itemid, &mut found);
                for s in found {
                    let room = o.ignore_stack_limit || self.item(s).amount < self.item_max_stackable(s);
                    if self.item(s).position > target && self.item_can_stack(s, i) && room {
                        target = self.item(s).position;
                    }
                }
            }
            if target == -1
                && let Some(ideal) = self.container_entity_owner(nc, true).and_then(|e| self.entities[&e].ideal_slot)
            {
                target = ideal;
                if target == i32::MIN {
                    return false;
                }
            }
            if target == -1 {
                if Some(nc) == self.item(i).parent {
                    return false;
                }
                let wear = self.container_has_flag(nc, cflag::CLOTHING) && self.def(i).is_wearable();
                let mine = self.wearable_of(i);
                for s in 0..self.container(nc).capacity {
                    let Some(slot) = self.container_get_slot(nc, s) else {
                        if self.item_can_move_to(i, o.source, nc, s) {
                            target = s;
                            break;
                        }
                        continue;
                    };
                    if wear && !self.wearable_of(slot).unwrap_or_default().can_exist_with(mine.as_ref()) {
                        target = s;
                        break;
                    }
                    if self.container_has_available_slots_defined(nc) && self.item_slots_conflict(i, slot) {
                        target = s;
                        break;
                    }
                }
                if wear && target == -1 {
                    target = self.container(nc).capacity - 1;
                }
            }
        }
        if target == -1 || !self.item_can_move_to(i, o.source, nc, target) {
            return false;
        }
        if target >= 0 && self.container_slot_taken(nc, i, target, false) {
            return self.move_onto_taken_slot(i, nc, target, auto, o);
        }
        if self.item(i).parent == Some(nc) {
            if target >= 0 && target != self.item(i).position && !self.container_slot_taken(nc, i, target, false) {
                let from = self.item(i).position;
                let a = Args { item: Some(i), slot: target, amount: from as f32, player: o.source, ..Default::default() };
                self.fire(nc, Event::PositionChanged, a, true);
                self.item_mut(i).position = target;
                self.item_mark_dirty(i);
                return true;
            }
            return false;
        }
        let max = self.container(nc).max_stack_size;
        if max > 0 && max < self.item(i).amount {
            if let Some(split) = self.item_split(i, max, self.stackable_item_ownership) {
                let once = MoveOpts { allow_stack: false, ..o };
                if !self.item_move_to_container(split, nc, target, once)
                    && old_parent.is_none_or(|p| !self.item_move_to_container(split, p, -1, MoveOpts { allow_stack: true, ..o }))
                {
                    // TODO(exact): needs Item.Drop at the container's drop position, DroppedBy = source.
                    self.effects.push(super::Effect::DropFromPlayer { item: split, player: o.source });
                }
            }
            return true;
        }
        if !self.container_can_accept(nc, i) {
            return false;
        }
        let owner = self.item_entity_owner(i);
        self.item_remove_from_container(i, o.source);
        self.item_remove_from_world(i);
        self.item_remove_conflicting_slots(i, nc, owner, o.source);
        self.item_mut(i).position = target;
        self.item_set_parent(i, Some(nc), o.source);
        true
    }

    /// `MoveToContainer` onto an occupied slot: stack onto it, else swap the two.
    fn move_onto_taken_slot(&mut self, i: ItemRef, nc: ContainerRef, target: i32, auto: bool, o: MoveOpts) -> bool {
        let slot2 = self.container_get_slot(nc, target);
        if slot2 == Some(i) {
            return false;
        }
        if o.allow_stack
            && let Some(s2) = slot2
            && self.item_can_stack(s2, i)
        {
            let num = if o.ignore_stack_limit { i32::MAX } else { self.item_max_stackable(s2) };
            if self.item(s2).amount >= num {
                return false;
            }
            let n = (num - self.item(s2).amount).min(self.item(i).amount);
            self.item_mut(s2).amount += n;
            let food = self.def(i).mods.iter().any(|m| matches!(m.kind, ItemModKind::FoodSpoiling { .. }));
            if food
                && let Some(mine) = self.item(i).instance_data.clone()
                && let Some(d) = self.item_mut(s2).instance_data.as_mut()
            {
                d.data_float = d.data_float.min(mine.data_float);
                d.refrigerated_seconds = d.refrigerated_seconds.min(mine.refrigerated_seconds);
            }
            let a = Args { item: Some(s2), amount: n as f32, player: o.source, ..Default::default() };
            self.fire(nc, Event::AddedToStack, a, true);
            self.item_mut(i).amount -= n;
            self.item_mark_dirty(s2);
            self.item_mark_dirty(i);
            if self.item(i).ownership.is_some() && self.item(s2).ownership.is_some() {
                self.item_transfer_ownership(i, Some(s2), n);
            }
            if self.item(i).amount <= 0 {
                self.item_remove_from_world(i);
                self.item_remove_from_container(i, o.source);
                self.item_remove(i, 0.0);
                return true;
            }
            return auto && self.item_move_to_container(i, nc, -1, MoveOpts { allow_swap: true, ..o });
        }
        let (Some(p1), true, Some(s2)) = (self.item(i).parent, o.allow_swap, slot2) else { return false };
        let pos1 = self.item(i).position;
        let (p2, pos2) = (self.item(s2).parent, self.item(s2).position);
        if !self.item_can_move_to(s2, o.source, p1, pos1) {
            return false;
        }
        let max1 = self.container(p1).max_stack_size;
        if max1 > 0 && self.item(s2).amount > max1 {
            let extra = self.item_split(s2, self.item(s2).amount - max1, self.stackable_item_ownership);
            let moved = match (extra, p2) {
                (Some(e), Some(p2)) => self.item_move_to_container(e, p2, -1, MoveOpts { allow_stack: false, allow_swap: false, ..o }),
                _ => false,
            };
            if !moved {
                // TODO(exact): vanilla dereferences a null split here.
                let Some(e) = extra else { return false };
                let back = self.item(e).amount;
                self.item_mut(s2).amount += back;
                if self.item(e).ownership.is_some() && self.item(s2).ownership.is_some() {
                    self.item_transfer_ownership(e, Some(s2), back);
                }
                self.item_remove(e, 0.0);
                return false;
            }
        }
        let (o1, o2) = (self.item_entity_owner(i), self.item_entity_owner(s2));
        self.item_remove_from_container(i, o.source);
        self.item_remove_from_container(s2, o.source);
        self.item_remove_conflicting_slots(i, nc, o1, o.source);
        self.item_remove_conflicting_slots(s2, p1, o2, o.source);
        let plain = MoveOpts { allow_stack: true, ignore_stack_limit: false, source: o.source, allow_swap: true };
        if !self.item_move_to_container(s2, p1, pos1, plain) || !self.item_move_to_container(i, nc, target, plain) {
            self.item_remove_from_container(i, o.source);
            self.item_remove_from_container(s2, o.source);
            self.item_set_parent(i, Some(p1), o.source);
            self.item_mut(i).position = pos1;
            self.item_set_parent(s2, p2, o.source);
            self.item_mut(s2).position = pos2;
        }
        true
    }
}
