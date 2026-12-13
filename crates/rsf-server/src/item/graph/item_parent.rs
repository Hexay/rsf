//! `Item` parenting (`SetParent`), removal and its world/held entity links.

use super::{ContainerRef, Effect, EntityKind, ItemGraph, ItemRef};

#[crate::probe::methods]
impl ItemGraph {
    /// port: Item.SetParent — `source` = `sourcePlayer` net id (0: null).
    #[crate::probe::hit]
    pub fn item_set_parent(&mut self, i: ItemRef, target: Option<ContainerRef>, source: u64) {
        if target == self.item(i).parent {
            return;
        }
        if let Some(p) = self.item(i).parent {
            self.container_remove(p, i, source);
            self.item_mut(i).parent = None;
        }
        match target {
            None => self.item_mut(i).position = 0,
            Some(t) => {
                self.item_mut(i).parent = Some(t);
                if !self.container_insert(t, i, source) {
                    self.item_remove(i, 0.0);
                    self.effects.push(Effect::Log("Item.SetParent caused remove - this shouldn't ever happen".into()));
                }
            }
        }
        self.item_mark_dirty(i);
        self.item_recalculate_parent_entity(i, false);
        let Some(mut c) = self.item(i).parent else {
            self.item_restore_held_entity_saving(i);
            return;
        };
        let forbid = loop {
            let ct = self.container(c);
            let unsaved = |e: u64| self.entity_ref(e).is_some_and(|e| !self.entities[&e].enable_saving);
            if unsaved(ct.entity_owner) || unsaved(ct.player_owner) {
                break true;
            }
            match ct.parent.and_then(|p| self.item(p).parent) {
                Some(n) => c = n,
                None => break false,
            }
        };
        if forbid {
            self.item_forbid_held_entity_saving(i);
        } else {
            self.item_restore_held_entity_saving(i);
        }
    }

    /// port: Item.ForbidHeldEntitySaving
    #[crate::probe::hit]
    pub fn item_forbid_held_entity_saving(&mut self, i: ItemRef) {
        self.held_entity_saving(i, false);
    }

    /// port: Item.RestoreHeldEntitySaving
    #[crate::probe::hit]
    pub fn item_restore_held_entity_saving(&mut self, i: ItemRef) {
        self.held_entity_saving(i, true);
    }

    fn held_entity_saving(&mut self, i: ItemRef, restore: bool) {
        if let Some(e) = self.item_held_entity(i) {
            self.effects.push(Effect::HeldEntitySaving { entity: e, restore });
        }
        let Some(c) = self.item(i).contents else { return };
        for ch in self.container(c).item_list.clone() {
            self.held_entity_saving(ch, restore);
        }
    }

    /// port: Item.RemoveFromContainer
    #[crate::probe::hit]
    pub fn item_remove_from_container(&mut self, i: ItemRef, source: u64) {
        if self.item(i).parent.is_some() {
            self.item_set_parent(i, None, source);
        }
    }

    /// port: Item.Remove — server mods' `OnRemove`, then queued with `ItemManager.RemoveItem`.
    #[crate::probe::hit]
    pub fn item_remove(&mut self, i: ItemRef, time: f32) {
        if self.item(i).remove_time > 0.0 {
            return;
        }
        if self.item(i).is_server {
            for m in 0..self.def(i).mods.len() {
                self.mod_on_remove(i, m);
            }
        }
        let now = self.time;
        let it = self.item_mut(i);
        it.remove_time = now + time;
        it.on_dirty = 0;
        it.position = -1;
        it.amount = 0;
        self.effects.push(Effect::RemoveItem { item: i, time });
    }

    /// port: Item.DoItemSlotsConflict
    #[crate::probe::hit]
    pub fn item_slots_conflict(&self, i: ItemRef, other: ItemRef) -> bool {
        self.def(i).occupy_slots & self.def(other).occupy_slots != 0
    }

    /// port: Item.RemoveConflictingSlots — server only, a container with slots defined; each
    /// conflicting item goes to the owning player (GiveItem) or the owner's inventory.
    #[crate::probe::hit]
    pub fn item_remove_conflicting_slots(&mut self, i: ItemRef, c: ContainerRef, owner: Option<u64>, source: u64) {
        if !self.item(i).is_server || !self.container_has_available_slots_defined(c) {
            return;
        }
        for other in self.container(c).item_list.clone() {
            if !self.item_slots_conflict(other, i) {
                continue;
            }
            self.item_remove_from_container(other, source);
            match owner.and_then(|o| self.entity_kind(o)) {
                // TODO(exact): needs BasePlayer.GiveItem
                Some(EntityKind::Player) => self.effects.push(Effect::GiveItem { player: owner.unwrap_or(0), item: other }),
                Some(EntityKind::ItemContainerEntity(inv)) => {
                    let o = super::item_move::MoveOpts { source, ..Default::default() };
                    self.item_move_to_container(other, inv, -1, o);
                }
                _ => {}
            }
        }
    }

    /// port: Item.RemoveFromWorld — `WorldItem.RemoveItem` then `Kill` for a live world entity.
    #[crate::probe::hit]
    pub fn item_remove_from_world(&mut self, i: ItemRef) {
        let Some(we) = self.item_world_entity(i) else { return };
        self.item_set_world_entity(i, None);
        self.item_on_removed_from_world(i);
        if let Some(c) = self.item(i).contents {
            self.container_on_removed_from_world(c);
        }
        if self.entity_ref(we).is_some() {
            if self.entity_kind(we) == Some(EntityKind::WorldItem) || self.entity_kind(we) == Some(EntityKind::DroppedItem) {
                self.effects.push(Effect::WorldItemRemoveItem(we));
            }
            self.effects.push(Effect::Kill { entity: we, gib: false });
        }
    }

    /// port: Item.SetWorldEntity
    #[crate::probe::hit]
    pub fn item_set_world_entity(&mut self, i: ItemRef, ent: Option<u64>) {
        match ent.and_then(|e| self.entity_ref(e)) {
            None => {
                self.item_mut(i).world_ent = 0;
                self.item_mark_dirty(i);
            }
            Some(e) if self.item(i).world_ent != e => {
                self.item_mut(i).world_ent = e;
                self.item_mark_dirty(i);
                self.item_on_moved_to_world(i);
                if let Some(c) = self.item(i).contents {
                    self.container_on_moved_to_world(c);
                }
            }
            Some(_) => {}
        }
    }

    /// port: Item.SetHeldEntity
    #[crate::probe::hit]
    pub fn item_set_held_entity(&mut self, i: ItemRef, ent: Option<u64>) {
        match ent.and_then(|e| self.entity_ref(e)) {
            None => {
                self.item_mut(i).held_entity = 0;
                self.item_mark_dirty(i);
            }
            Some(e) if self.item(i).held_entity == e => {}
            Some(e) => {
                self.item_mut(i).held_entity = e;
                self.item_mark_dirty(i);
                if self.entity_kind(e) == Some(EntityKind::HeldEntity) {
                    self.effects.push(Effect::SetupHeldEntity { entity: e, item: i });
                }
            }
        }
    }
}
