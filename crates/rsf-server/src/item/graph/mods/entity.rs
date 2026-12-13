//! ItemModEntity: an item's held entity (create, parent, kill) and ItemModDeployable's lookup.

use super::super::{Effect, EntityKind, GEntity, ItemGraph, ItemRef};
use super::ItemModKind;

/// `BaseEntity.Flags.Disabled`.
const FLAG_DISABLED: i32 = 0x40;

#[crate::probe::methods]
impl ItemGraph {
    fn entity_mod(&self, i: ItemRef, m: usize) -> (u32, u32, bool, bool) {
        match *self.mod_kind(i, m) {
            ItemModKind::Entity { entity_prefab, default_bone, player_only_entity, destroy_entity_when_broken } => {
                (entity_prefab, default_bone, player_only_entity, destroy_entity_when_broken)
            }
            _ => (0, 0, false, false),
        }
    }

    /// port: ItemModEntity.OnChanged
    #[crate::probe::hit]
    pub fn entity_on_changed(&mut self, i: ItemRef) {
        if let Some(h) = self.item_held_entity(i).filter(|&h| self.entity_kind(h) == Some(EntityKind::HeldEntity)) {
            self.effects.push(Effect::HeldOnItemChanged { entity: h, item: i });
        }
    }

    /// port: ItemModEntity.OnItemCreated
    #[crate::probe::hit]
    pub fn entity_on_item_created(&mut self, i: ItemRef, m: usize, player_only: bool) {
        if self.item_held_entity(i).is_none() && !player_only {
            self.entity_create_entity(i, m);
        }
    }

    /// port: ItemModEntity.CreateEntity — the net id is `uids`' next; none = CreateEntity null.
    #[crate::probe::hit]
    pub fn entity_create_entity(&mut self, i: ItemRef, m: usize) {
        let (prefab, _, _, destroy_when_broken) = self.entity_mod(i, m);
        if destroy_when_broken && self.item_is_broken(i) {
            return;
        }
        let Some(id) = self.uids.pop_front() else {
            self.effects.push(Effect::Log(format!("Couldn't create item entity ({prefab})")));
            return;
        };
        self.entities.insert(id, GEntity { kind: EntityKind::HeldEntity, enable_saving: true, ..Default::default() });
        self.effects.push(Effect::SpawnHeldEntity { entity: id, prefab, skin: self.item(i).skin });
        self.effects.push(Effect::LimitNetworking { entity: id, on: true });
        self.item_set_held_entity(i, Some(id));
    }

    /// port: ItemModEntity.OnRemove — the held entity killed and unlinked. TODO(exact): the
    /// prefab-mismatch error needs the entity's prefab id.
    #[crate::probe::hit]
    pub fn entity_on_remove(&mut self, i: ItemRef, _prefab: u32) {
        let Some(h) = self.item_held_entity(i) else { return };
        self.effects.push(Effect::Kill { entity: h, gib: false });
        self.entities.remove(&h);
        self.item_set_held_entity(i, None);
    }

    /// port: ItemModEntity.ParentToParent — onto the parent item's world (else held) entity.
    #[crate::probe::hit]
    pub fn entity_parent_to_parent(&mut self, i: ItemRef, ours: u64, bone: u32) -> bool {
        let Some(parent) = self.item_parent_item(i) else { return false };
        if self.item_is_backpack(parent) {
            return false;
        }
        let target = self.item_world_entity(parent).or_else(|| self.item_held_entity(parent)).unwrap_or(0);
        self.effects.push(Effect::EntityFlag { entity: ours, flag: FLAG_DISABLED, on: false });
        self.effects.push(Effect::SendNetworkUpdate(ours));
        self.effects.push(Effect::LimitNetworking { entity: ours, on: false });
        self.effects.push(Effect::SetEntityParent { entity: ours, parent: target, bone });
        true
    }

    /// port: ItemModEntity.ParentToPlayer — a HeldEntity takes the root container's owner.
    #[crate::probe::hit]
    pub fn entity_parent_to_player(&mut self, i: ItemRef, ours: u64) -> bool {
        if self.entity_kind(ours) != Some(EntityKind::HeldEntity) {
            return false;
        }
        let player = self.item_root_container(i).and_then(|c| self.container_owner_player(c)).unwrap_or(0);
        self.effects.push(Effect::HeldOwner { entity: ours, player });
        true
    }

    /// port: ItemModEntity.OnParentChanged
    #[crate::probe::hit]
    pub fn entity_on_parent_changed(&mut self, i: ItemRef, m: usize) {
        let (_, bone, player_only, _) = self.entity_mod(i, m);
        let mut held = self.item_held_entity(i);
        if player_only {
            let owner = self.item_owner_player(i);
            match (owner, held) {
                (None, Some(h)) => {
                    self.effects.push(Effect::Kill { entity: h, gib: false });
                    self.entities.remove(&h);
                    held = None;
                    self.item_set_held_entity(i, None);
                }
                (Some(_), None) => {
                    self.entity_create_entity(i, m);
                    held = self.item_held_entity(i);
                }
                _ => {}
            }
        }
        let Some(h) = held else { return };
        if self.entity_parent_to_parent(i, h, bone) || self.entity_parent_to_player(i, h) {
            return;
        }
        self.effects.push(Effect::SetEntityParent { entity: h, parent: 0, bone: 0 });
        self.effects.push(Effect::LimitNetworking { entity: h, on: true });
        self.effects.push(Effect::EntityFlag { entity: h, flag: FLAG_DISABLED, on: true });
        self.effects.push(Effect::SendNetworkUpdate(h));
    }

    /// port: ItemModEntity.CollectedForCrafting
    #[crate::probe::hit]
    pub fn entity_collected_for_crafting(&mut self, i: ItemRef, crafter: u64) {
        if let Some(h) = self.item_held_entity(i).filter(|&h| self.entity_kind(h) == Some(EntityKind::HeldEntity)) {
            self.effects.push(Effect::HeldCollectedForCrafting { entity: h, item: i, crafter });
        }
    }
}

/// port: ItemModDeployable.GetDeployable — the prefab's `Deployable` attribute when the prefab
/// exists (`find` = `prefabAttribute.Find<Deployable>`).
#[crate::probe::hit]
pub fn deployable_get_deployable<T>(prefab: u32, exists: bool, find: impl FnOnce(u32) -> Option<T>) -> Option<T> {
    if !exists {
        return None;
    }
    find(prefab)
}
