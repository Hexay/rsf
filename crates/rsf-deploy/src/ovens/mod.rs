//! Ovens: `BaseOven` and the subclasses that keep its cook loop (furnaces, campfire, BBQ, refinery,
//! `Stove`, `Composter`, `ElectricOven`): slot rules, on/off, the auto state, the cook tick
//! (`BaseOvenWorkQueue.RunJob` → `Cook` → `IncreaseCookTime` → `ItemModCookable.CycleCooking`,
//! `ConsumeFuel`), `OvenFull` / `PauseCooking`, visual food and `Save`'s fields
//! (docs/server/BASE.md § Ovens). Items an oven removes stay in `items` as vanilla's deferred
//! `Item.Remove` leaves them (amount 0, position -1, `removed`) until the engine purges them.

mod cook;
mod items;
mod lifecycle;
mod slots;
mod state;
mod visual;

pub use cook::{consume_fuel, cook, increase_cook_time, remove, run_job};
pub use lifecycle::{do_server_destroy, on_parent_changing};
pub use items::{base_on_item_added_or_removed, move_to_container, on_item_added_or_removed, purge};
pub use slots::{
    automatically_start_cooking, can_run_with_no_fuel, can_run_with_no_fuel_unrouted, can_stack, cooking_temperature, find_burnable, get_ideal_slot,
    get_temperature, has_input_items, is_always_on, is_burnable_item, is_material_input, is_output_item, item_filter,
    smelting_speed, temperature_of,
};
pub use state::{oven_full, pause_cooking, start_cooking, stop_cooking, update_auto_state, update_is_cooking};
pub use visual::{cook_visuals, on_item_added_or_removed_visual_food, update_visual_food_amount};

use crate::env::Env;

/// `BaseEntity.Flags` the ovens read.
pub mod flags {
    pub const ON: i32 = 0x2;
    /// `Flag_CookingPaused`
    pub const RESERVED8: i32 = 0x10000;
    /// `AlwaysOn`
    pub const RESERVED9: i32 = 0x20000;
    /// `Flag_IsCooking`
    pub const RESERVED10: i32 = 0x40000;
}

/// `Item.Flag`s the ovens set.
pub mod item_flags {
    pub const ON_FIRE: i32 = 0x4;
    pub const COOKING: i32 = 0x10;
}

/// `BaseOven.UpdateRate`
pub const UPDATE_RATE: f32 = 0.5;
/// `BaseOven.VisualUpdateRate`
pub const VISUAL_UPDATE_RATE: f32 = 0.05;

/// The oven's C# class where it changes behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Base,
    Stove,
    Composter,
    Electric,
}

impl Kind {
    pub fn class(self) -> &'static str {
        match self {
            Kind::Base => "BaseOven",
            Kind::Stove => "Stove",
            Kind::Composter => "Composter",
            Kind::Electric => "ElectricOven",
        }
    }
}

/// An oven prefab's serialized fields (`temperature` is the `TemperatureType` index).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OvenDef {
    pub kind: Kind,
    pub temperature: i32,
    /// `fuelType.itemid`
    pub fuel_type: Option<i32>,
    pub smelt_speed: i32,
    pub fuel_slots: i32,
    pub input_slots: i32,
    pub output_slots: i32,
    pub allow_byproduct_creation: bool,
    pub has_open_flame: bool,
    pub visual_food: bool,
}

impl OvenDef {
    /// `_inputSlotIndex` (PreInitShared)
    pub fn input_index(&self) -> i32 {
        self.fuel_slots
    }

    /// `_outputSlotIndex`
    pub fn output_index(&self) -> i32 {
        self.fuel_slots + self.input_slots
    }

    /// `inventorySlots` (ServerInit)
    pub fn capacity(&self) -> i32 {
        self.fuel_slots + self.input_slots + self.output_slots
    }
}

/// `CookableItemInfo` (an `ItemModCookable`'s, or an `ItemModCompostable`'s: fertilizer, 300 s, 29–31°).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CookInfo {
    pub become_on_cooked: Option<i32>,
    pub cook_time: f32,
    pub amount_of_become: f32,
    pub low_temp: i32,
    pub high_temp: i32,
    pub set_cooking_flag: bool,
}

impl CookInfo {
    /// port: CookableItemInfo.CanBeCookedByAtTemperature
    pub fn can_be_cooked_at(&self, t: f32) -> bool {
        t > self.low_temp as f32 && t < self.high_temp as f32
    }
}

/// `ItemModBurnable`
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BurnInfo {
    pub fuel_amount: f32,
    pub byproduct_item: Option<i32>,
    pub byproduct_amount: i32,
    pub byproduct_chance: f32,
}

/// What the ovens read of an item definition.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ItemInfo {
    pub stackable: i32,
    pub cookable: Option<CookInfo>,
    pub compostable: Option<CookInfo>,
    pub burnable: Option<BurnInfo>,
    /// `Item.onCycle` is subscribed (ItemModCookable, or ItemModCompostable producing fertilizer).
    pub cycles: bool,
}

/// An item in the oven's container.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OvenItem {
    pub uid: u64,
    pub itemid: i32,
    pub amount: i32,
    pub position: i32,
    /// `Item.Flag` bits.
    pub flags: i32,
    pub fuel: f32,
    pub cook_time_left: f32,
    pub skin: u64,
    /// Not at full condition (`CanStack` refuses it).
    pub damaged: bool,
    /// `Item.Remove` ran: still in `itemList` until the engine's `DoRemove`.
    pub removed: bool,
}

impl OvenItem {
    pub fn has(&self, flag: i32) -> bool {
        self.flags & flag != 0
    }

    /// `SetFlag(flag, on)` — `true` when it changed (the caller's `MarkDirty`).
    pub fn set(&mut self, flag: i32, on: bool) -> bool {
        let old = self.flags;
        self.flags = if on { old | flag } else { old & !flag };
        old != self.flags
    }
}

/// `BaseOven.CookingItem` (visual food).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CookingItem {
    pub item: u64,
    pub slot_index: i32,
    pub progress: f32,
    pub itemid: i32,
    pub byproduct_itemid: i32,
    pub initial_stack: i32,
}

/// An oven's server state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Oven {
    pub id: u64,
    pub def: OvenDef,
    pub flags: i32,
    /// `inventory.temperature`
    pub temperature: f32,
    pub capacity: i32,
    /// `inventory.itemList`, in list order.
    pub items: Vec<OvenItem>,
    /// In `cookQueue`.
    pub queued: bool,
    /// `lastCookUpdate` / `lastCookVisualsUpdate`: the `Time.time` each `TimeSince` counts from.
    pub last_cook: f32,
    pub last_cook_visuals: f32,
    pub cooking_items: Vec<CookingItem>,
    /// `ElectricOven.spawnedIo` (net id, 0: none).
    pub spawned_io: u64,
}

impl Oven {
    pub fn has(&self, flag: i32) -> bool {
        self.flags & flag != 0
    }

    pub fn is_on(&self) -> bool {
        self.has(flags::ON)
    }

    /// `inventory.GetSlot(i)`: the live item at position `i`.
    pub fn slot(&self, i: i32) -> Option<usize> {
        self.items.iter().position(|x| x.position == i && !x.removed)
    }

    pub fn item(&self, uid: u64) -> Option<usize> {
        self.items.iter().position(|x| x.uid == uid)
    }
}

/// How a flag change reaches the network (`FlagsUpdateMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Update {
    /// `SendNetworkUpdate_Flags`
    Flags,
    /// `SendNetworkUpdate`
    Full,
}

/// What the oven ports ask the engine besides [`Env`].
pub trait OvenEnv: Env {
    fn item_info(&mut self, itemid: i32) -> Option<ItemInfo>;
    /// `BaseOven._materialOutputCache[temperature]` holds `itemid`.
    fn is_material_output(&mut self, temperature: f32, itemid: i32) -> bool;
    /// `ItemManager.Create(itemid, amount)`: a new uid, `fuel` / `cookTimeLeft` from its mods.
    fn create_item(&mut self, itemid: i32, amount: i32) -> OvenItem;
    /// `Item.Drop(inventory.dropPosition, inventory.dropVelocity)`.
    fn drop_item(&mut self, oven: &Oven, item: OvenItem);
    /// `UnityEngine.Random.value` / `Range(min, max)`.
    fn random_value(&mut self) -> f32;
    fn random_range(&mut self, min: f32, max: f32) -> f32;
    /// `Time.time`
    fn now(&mut self) -> f32;
    /// `IOEntity.IsPowered()` of ElectricOven's IO child.
    fn is_powered(&mut self, io: u64) -> bool;
    /// `Creative.alwaysOnEnabled`
    fn always_on_enabled(&mut self) -> bool {
        false
    }
    /// `Invoke(method, delay)` on the oven.
    fn invoke(&mut self, _oven: &Oven, _method: &'static str, _delay: f32) {}
    /// `OnFlagsChanged` + the update mode's send, after `oven.flags` changed from `old`.
    fn flags_changed(&mut self, _oven: &Oven, _old: i32, _update: Option<Update>) {}
    /// `SingletonComponent<NpcFireManager>.Instance.Add(this)` (`on`) / `.Remove(this)`.
    fn npc_fire(&mut self, _oven: &Oven, _on: bool) {}
    /// `SendNetworkUpdate` without a flag change.
    fn send_update(&mut self, _oven: &Oven) {}
    /// `SendNetworkUpdate_Flags` without a flag change.
    fn send_flags(&mut self, _oven: &Oven) {}
    /// `Item.MarkDirty` / `ItemContainer.MarkDirty` of the oven's container.
    fn dirty(&mut self, _oven: &Oven) {}
    /// `GetSlot(Slot.FireMod).SendMessage("Cook", deltaTime)` (a WaterPurifier's).
    fn fire_mod_cook(&mut self, _oven: &Oven, _dt: f32) {}
    /// ModularCarOven.OnCooked's water test: true = `StopCooking` ends the cook step.
    fn stops_after_cook(&mut self, _oven: &Oven) -> bool {
        false
    }
    /// Oxide's OnFuelConsume(oven, fuel, burnable) at the start of ConsumeFuel: true = skipped.
    fn on_fuel_consume(&mut self, _oven: &Oven, _fuel: &OvenItem) -> bool {
        false
    }
    /// Oxide's OnFindBurnable(oven) at the start of FindBurnable: `Some` = a plugin's Item (uid).
    fn on_find_burnable(&mut self, _oven: &Oven) -> Option<u64> {
        None
    }
    /// BaseOven.get_CanRunWithNoFuel through a Harmony patch, `native` = its body's answer.
    fn route_can_run_with_no_fuel(&mut self, _oven: &Oven, native: bool) -> bool {
        native
    }
    /// `StorageContainer.DoServerDestroy` (the base chain BaseOven's override calls first).
    fn base_do_server_destroy(&mut self, _oven: &Oven) {}
    /// `Sprinkler.SplashableGrid.DeregisterEntity(oven)`.
    fn splashable_deregister(&mut self, _oven: &Oven) {}
    /// `BaseEntity.OnParentChanging(old, new)` (net ids).
    fn base_on_parent_changing(&mut self, _oven: &Oven, _old: Option<u64>, _new: Option<u64>) {}
    /// `Sprinkler.SplashableGrid.OnParentChanged(oven, old, new)`.
    fn splashable_on_parent_changed(&mut self, _oven: &Oven, _old: Option<u64>, _new: Option<u64>) {}
}

/// `body` as vanilla's `f` on the oven, traced.
pub(crate) fn traced<E: OvenEnv + ?Sized, T: crate::env::Ret>(
    env: &mut E,
    f: &str,
    o: &Oven,
    args: &[(&str, serde_json::Value)],
    body: impl FnOnce(&mut E) -> T,
) -> T {
    crate::env::traced(env, f, o.id, args, body)
}

/// A flag set through `StartSetFlags(update)` / `SetFlagLocal` (`update` None): a change runs
/// `OnFlagsChanged` and the update.
pub fn set_flags(env: &mut dyn OvenEnv, o: &mut Oven, set: &[(i32, bool)], update: Option<Update>) {
    let old = o.flags;
    for &(f, on) in set {
        o.flags = if on { o.flags | f } else { o.flags & !f };
    }
    if o.flags != old {
        env.flags_changed(o, old, update);
    }
}
