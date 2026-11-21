//! `ItemMod` and the subclasses item code dispatches to. A definition's `itemMods` is
//! `GetComponentsInChildren<ItemMod>`: [`ModEntry::object`] groups the ones on one GameObject
//! (`siblingMods`), and action lists index into the same array.

pub mod actions;
pub mod conditions;
pub mod container;
pub mod cook;
pub mod entity;
pub mod oxygen;
pub mod rads;
pub mod wearable;

use super::{ItemGraph, ItemRef};

#[derive(Debug, Clone, PartialEq)]
pub struct ModEntry {
    /// The GameObject the component sits on (0: the definition's own).
    pub object: u32,
    pub kind: ItemModKind,
}

/// `ItemModContainer`'s serialized fields (also the base of ArmorSlot, Bait, Rads).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ContainerMod {
    pub capacity: i32,
    pub max_stack_size: i32,
    pub container_volume: i32,
    pub container_flags: i32,
    pub only_allowed_contents: i32,
    pub only_allowed_item_type: Option<i32>,
    pub available_slots: Vec<i32>,
    pub valid_item_whitelist: Vec<i32>,
    /// `defaultContents` as `(itemid, amount)`.
    pub default_contents: Vec<(i32, f32)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ItemModKind {
    /// A mod without an override the server reaches.
    Other(String),
    ActionChange { actions: Vec<usize> },
    ActionContainerChange { actions: Vec<usize> },
    Backpack { container_volume_when_filled: i32 },
    Burnable { fuel_amount: f32 },
    Compostable { total_fertilizer_produced: f32, bait_value: f32 },
    Cookable { cook_time: f32 },
    Cycle { actions: Vec<usize>, time_between_cycles: f32, timer_start: f32, only_advance_timer_when_pass: bool },
    ConditionHasCondition { condition_target: f32, condition_fraction_target: f32, less_than: bool },
    ConditionHasContents { item_def: Option<i32>, required_state: bool },
    ConditionHasFlag { flag: i32, required_state: bool },
    ConditionInWater { required_state: bool },
    ConditionIsSleeping { required_state: bool },
    Container(ContainerMod),
    /// `capacity` is the component's, which `CreateAtCapacity` overwrites (shared by every item).
    ContainerArmorSlot { base: ContainerMod, min_slots: i32, max_slots: i32, crafted_items_only: bool },
    BaitContainer(ContainerMod),
    ContainerRads(ContainerMod),
    Entity { entity_prefab: u32, default_bone: u32, player_only_entity: bool, destroy_entity_when_broken: bool },
    FoodSpoiling { total_spoil_time_hours: f32 },
    GiveOxygen(oxygen::GiveOxygen),
    SetFrequency { default_frequency: i32 },
    Sound { effect: String, action_type: i32 },
    SwitchFlag { flag: i32, state: bool },
    Wearable(wearable::Wearable),
}

impl ItemModKind {
    pub fn backpack_volume(&self) -> Option<i32> {
        match self {
            Self::Backpack { container_volume_when_filled } => Some(*container_volume_when_filled),
            _ => None,
        }
    }

    pub fn container(&self) -> Option<&ContainerMod> {
        match self {
            Self::Container(c) | Self::BaitContainer(c) | Self::ContainerRads(c) => Some(c),
            Self::ContainerArmorSlot { base, .. } => Some(base),
            _ => None,
        }
    }
}

impl ItemGraph {
    pub fn mod_kind(&self, i: ItemRef, m: usize) -> &ItemModKind {
        &self.def(i).mods[m].kind
    }

    /// The `itemMods` indices sharing mod `m`'s GameObject (`siblingMods`), in order.
    pub fn mod_siblings(&self, i: ItemRef, m: usize) -> Vec<usize> {
        let mods = &self.def(i).mods;
        (0..mods.len()).filter(|&k| mods[k].object == mods[m].object).collect()
    }

    pub fn mod_on_changed(&mut self, i: ItemRef, m: usize) {
        match self.mod_kind(i, m).clone() {
            ItemModKind::ActionChange { actions } => self.action_change_on_changed(i, &actions),
            ItemModKind::Entity { .. } => self.entity_on_changed(i),
            _ => {}
        }
    }

    pub fn mod_on_item_created(&mut self, i: ItemRef, m: usize) {
        match self.mod_kind(i, m).clone() {
            ItemModKind::Backpack { .. } => self.backpack_on_item_created(i),
            ItemModKind::Burnable { fuel_amount } => self.burnable_on_item_created(i, fuel_amount),
            ItemModKind::Compostable { total_fertilizer_produced, .. } => {
                self.compostable_on_item_created(i, total_fertilizer_produced)
            }
            ItemModKind::Cookable { cook_time } => self.cookable_on_item_created(i, cook_time),
            ItemModKind::Cycle { timer_start, .. } => self.cycle_on_item_created(i, m, timer_start),
            ItemModKind::Container(_) | ItemModKind::BaitContainer(_) => self.mod_container_on_item_created(i, m),
            ItemModKind::ContainerArmorSlot { base, .. } => self.armor_slot_on_item_created(i, base.capacity),
            ItemModKind::ContainerRads(_) => self.rads_on_item_created(i, m),
            ItemModKind::Entity { player_only_entity, .. } => self.entity_on_item_created(i, m, player_only_entity),
            ItemModKind::FoodSpoiling { total_spoil_time_hours } => {
                self.food_spoiling_on_item_created(i, total_spoil_time_hours)
            }
            ItemModKind::SetFrequency { default_frequency } => self.set_frequency_on_item_created(i, default_frequency),
            _ => {}
        }
    }

    pub fn mod_on_virgin_item(&mut self, i: ItemRef, m: usize, player: u64) {
        match self.mod_kind(i, m).clone() {
            ItemModKind::Container(c) | ItemModKind::BaitContainer(c) | ItemModKind::ContainerRads(c) => {
                self.mod_container_on_virgin_item(i, &c)
            }
            ItemModKind::ContainerArmorSlot { .. } => self.armor_slot_on_virgin_item(i, m, player),
            _ => {}
        }
    }

    pub fn mod_on_remove(&mut self, i: ItemRef, m: usize) {
        match self.mod_kind(i, m).clone() {
            ItemModKind::ContainerRads(_) => self.rads_on_remove(i),
            ItemModKind::Entity { entity_prefab, .. } => self.entity_on_remove(i, entity_prefab),
            ItemModKind::FoodSpoiling { .. } => self.food_spoiling_on_remove(i),
            _ => {}
        }
    }

    pub fn mod_on_parent_changed(&mut self, i: ItemRef, m: usize) {
        match self.mod_kind(i, m).clone() {
            ItemModKind::ActionContainerChange { actions } => self.action_container_change_on_parent_changed(i, &actions),
            ItemModKind::ContainerRads(_) => self.rads_process_from_parent(i, false),
            ItemModKind::Entity { .. } => self.entity_on_parent_changed(i, m),
            ItemModKind::Sound { effect, action_type } => self.sound_on_parent_changed(i, &effect, action_type),
            // TODO(exact): ItemModFoodSpoiling.OnParentChanged (ported as clocks::spoil).
            _ => {}
        }
    }

    pub fn mod_on_moved_to_world(&mut self, _i: ItemRef, _m: usize) {}

    pub fn mod_on_removed_from_world(&mut self, _i: ItemRef, _m: usize) {}

    pub fn mod_collected_for_crafting(&mut self, i: ItemRef, m: usize, crafter: u64) {
        match self.mod_kind(i, m).clone() {
            ItemModKind::Container(_)
            | ItemModKind::BaitContainer(_)
            | ItemModKind::ContainerRads(_)
            | ItemModKind::ContainerArmorSlot { .. } => self.mod_container_collected_for_crafting(i, crafter),
            ItemModKind::Entity { .. } => self.entity_collected_for_crafting(i, crafter),
            _ => {}
        }
    }

    /// `ItemMod.Passes` (virtual).
    pub fn mod_passes(&self, i: ItemRef, m: usize) -> bool {
        self.condition_passes(i, self.mod_kind(i, m))
    }

    /// `ItemMod.DoAction` (virtual).
    pub fn mod_do_action(&mut self, i: ItemRef, m: usize, player: u64) {
        match self.mod_kind(i, m).clone() {
            ItemModKind::SwitchFlag { flag, state } => self.switch_flag_do_action(i, flag, state),
            ItemModKind::GiveOxygen(g) => self.give_oxygen_do_action(i, m, &g, player),
            _ => {}
        }
    }
}
