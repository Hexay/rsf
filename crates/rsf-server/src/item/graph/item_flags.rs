//! `Item` flag, state and accessor methods.

use super::{ContainerRef, ItemGraph, ItemRef};

/// `Item.Flag`.
pub mod flag {
    pub const PLACEHOLDER: i32 = 1;
    pub const IS_ON: i32 = 2;
    pub const ON_FIRE: i32 = 4;
    pub const IS_LOCKED: i32 = 8;
    pub const COOKING: i32 = 0x10;
    pub const RADIOACTIVE: i32 = 0x20;
    pub const REFRIGERATED: i32 = 0x40;
    pub const IN_REFRIGERATED_CONTAINER: i32 = 0x80;
}

/// `ItemDefinition.Flag.Backpack`.
pub const DEF_FLAG_BACKPACK: u32 = 8;

#[crate::probe::methods]
impl ItemGraph {
    /// port: Item.HasFlag
    #[crate::probe::hit]
    pub fn item_has_flag(&self, i: ItemRef, f: i32) -> bool {
        self.item(i).flags & f == f
    }

    /// port: Item.SetFlag
    #[crate::probe::hit]
    pub fn item_set_flag(&mut self, i: ItemRef, f: i32, b: bool) {
        let it = self.item_mut(i);
        if b {
            it.flags |= f;
        } else {
            it.flags &= !f;
        }
    }

    /// port: Item.IsOn
    #[crate::probe::hit]
    pub fn item_is_on(&self, i: ItemRef) -> bool {
        self.item_has_flag(i, flag::IS_ON)
    }

    /// port: Item.IsLocked
    #[crate::probe::hit]
    pub fn item_is_locked(&self, i: ItemRef) -> bool {
        if !self.item_has_flag(i, flag::IS_LOCKED) {
            return self.item(i).parent.is_some_and(|p| self.container_is_locked(p));
        }
        true
    }

    /// port: Item.get_blueprintTarget
    #[crate::probe::hit]
    pub fn item_blueprint_target(&self, i: ItemRef) -> i32 {
        self.item(i).instance_data.as_ref().map_or(0, |d| d.blueprint_target)
    }

    /// port: Item.IsBlueprint
    #[crate::probe::hit]
    pub fn item_is_blueprint(&self, i: ItemRef) -> bool {
        self.item_blueprint_target(i) != 0
    }

    /// port: Item.IsBackpack
    #[crate::probe::hit]
    pub fn item_is_backpack(&self, i: ItemRef) -> bool {
        self.def(i).flags & DEF_FLAG_BACKPACK != 0
    }

    /// port: Item.HasItemOwnership
    #[crate::probe::hit]
    pub fn item_has_ownership(&self, i: ItemRef) -> bool {
        self.item(i).ownership.as_ref().is_some_and(|s| !s.is_empty())
    }

    /// port: Item.IsValid
    #[crate::probe::hit]
    pub fn item_is_valid(&self, i: ItemRef) -> bool {
        self.item(i).remove_time <= 0.0
    }

    /// port: Item.get_despawnMultiplier — the definition's (`truth::rarity::despawn_multiplier`).
    #[crate::probe::hit]
    pub fn item_despawn_multiplier(&self, i: ItemRef) -> i32 {
        self.def(i).despawn_multiplier
    }

    /// port: Item.get_HasOnCycle
    #[crate::probe::hit]
    pub fn item_has_on_cycle(&self, i: ItemRef) -> bool {
        !self.item(i).on_cycle.is_empty()
    }

    /// port: Item.get_parentItem
    #[crate::probe::hit]
    pub fn item_parent_item(&self, i: ItemRef) -> Option<ItemRef> {
        self.item(i).parent.and_then(|p| self.container(p).parent)
    }

    /// port: Item.GetWorldEntity
    #[crate::probe::hit]
    pub fn item_world_entity(&self, i: ItemRef) -> Option<u64> {
        self.entity_ref(self.item(i).world_ent)
    }

    /// port: Item.GetHeldEntity
    #[crate::probe::hit]
    pub fn item_held_entity(&self, i: ItemRef) -> Option<u64> {
        self.entity_ref(self.item(i).held_entity)
    }

    /// port: Item.IsDroppedInWorld
    #[crate::probe::hit]
    pub fn item_is_dropped_in_world(&self, i: ItemRef) -> bool {
        self.item_world_entity(i).is_some()
    }

    /// port: Item.GetOwnerPlayer
    #[crate::probe::hit]
    pub fn item_owner_player(&self, i: ItemRef) -> Option<u64> {
        self.item(i).parent.and_then(|p| self.container_owner_player(p))
    }

    /// port: Item.GetEntityOwner
    #[crate::probe::hit]
    pub fn item_entity_owner(&self, i: ItemRef) -> Option<u64> {
        self.item(i).parent.and_then(|p| self.container_entity_owner(p, false))
    }

    /// port: Item.GetChildItemCount
    #[crate::probe::hit]
    pub fn item_child_item_count(&self, i: ItemRef) -> usize {
        self.item(i).contents.map_or(0, |c| self.container(c).item_list.len())
    }

    /// port: Item.MaxStackable
    #[crate::probe::hit]
    pub fn item_max_stackable(&self, i: ItemRef) -> i32 {
        let mut num = self.def(i).stackable;
        if let Some(p) = self.item(i).parent.map(|p| self.container(p))
            && p.max_stack_size > 0
        {
            num = if p.allow_items_to_increase_to_max_stack_size {
                p.max_stack_size.max(num)
            } else {
                p.max_stack_size.min(num)
            };
        }
        num
    }

    /// port: Item.GetWorldModel
    #[crate::probe::hit]
    pub fn item_world_model(&self, i: ItemRef) -> u32 {
        self.def(i).world_model_for(self.item(i).amount)
    }

    /// The container `i` holds as `contents`, if any.
    pub fn item_contents(&self, i: ItemRef) -> Option<ContainerRef> {
        self.item(i).contents
    }
}
