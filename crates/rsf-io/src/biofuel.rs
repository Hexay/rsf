//! BiofuelGenerator: a ContainerIOEntity that turns food (slots 0–2) into low grade fuel (slot 3)
//! while powered and stirred. Item rules, power overrides and `UpdateProcessingProgress` here;
//! the cook tick, the output and stirring in `biofuel_process`, lifecycle and item callbacks in
//! `biofuel_items`. The host mirrors [`Biofuel::items`]
//! into its ItemContainer whenever [`Biofuel::dirty`] is set (docs/server/DEPLOYABLES.md § Biofuel).

use crate::base;
use crate::graph::{Io, RESERVED1, RESERVED3, RESERVED4, RESERVED5, RESERVED8, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};

/// `Item.Flag.Cooking`
pub const COOKING: i32 = 0x10;
pub const PROCESS_FOOD: &str = "ProcessFood";
pub const UPDATE_STIR_CHARGE: &str = "UpdateStirCharge";
/// `BiofuelGenerator.OutputSlot`
pub const OUTPUT_SLOT: i32 = 3;
/// The host's `StirMount.DismountAllPlayers()` request.
pub const DISMOUNT_ALL: &str = "BaseMountable.DismountAllPlayers";

/// What the generator reads of an item's definition.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Food {
    /// `ItemModConsumable.GetBiofuelCalories()` (0 without one).
    pub calories: f32,
    /// `ItemModConsumable.overrideBiofuelCalories`
    pub override_calories: bool,
    /// `category == Food` or an `ItemModCompostable` (TotalFertilizerProduced > 0).
    pub organic_class: bool,
}

/// An item definition's [`Food`] from truth items.json (`category`, `components`).
pub fn food(category: &str, components: &[serde_json::Map<String, serde_json::Value>]) -> Food {
    let of = |t: &str| components.iter().find(|c| c.get("$type").and_then(|v| v.as_str()) == Some(t));
    let num = |c: &serde_json::Map<String, serde_json::Value>, k: &str| c.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let compostable = of("ItemModCompostable").is_some_and(|c| num(c, "TotalFertilizerProduced") > 0.0);
    let mut f = Food { organic_class: category == "Food" || compostable, ..Default::default() };
    if let Some(c) = of("ItemModConsumable") {
        f.override_calories = c.get("overrideBiofuelCalories").and_then(|v| v.as_bool()).unwrap_or(false);
        // GetBiofuelCalories: the override, else the first Calories effect (GetIfType)
        f.calories = if f.override_calories {
            num(c, "biofuelCalories")
        } else {
            let effects = c.get("effects").and_then(|v| v.as_array()).map(Vec::as_slice).unwrap_or(&[]);
            effects.iter().find(|e| e.get("type").and_then(|t| t.as_str()) == Some("Calories")).and_then(|e| e.get("amount")?.as_f64()).unwrap_or(0.0) as f32
        };
    }
    f
}

/// An item in the generator's inventory.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BioItem {
    /// 0: created by the graph, the host gives it one when mirroring.
    pub uid: u64,
    pub itemid: i32,
    pub amount: i32,
    pub position: i32,
    pub flags: i32,
    pub cook_time_left: f32,
    /// `info.stackable` (`MaxStackable()`: the generator's `maxStackSize` is 0).
    pub stackable: i32,
    pub food: Food,
    /// `Item.Remove()` ran (position -1, amount 0) until `ItemManager.DoRemoves`.
    pub removing: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Biofuel {
    pub power_consumption: i32,
    pub process_interval: f32,
    pub calories_per_fuel: f32,
    pub fuel_per_stir: i32,
    pub waste_items: Vec<i32>,
    /// `lowgradefuel`'s itemid and stackable.
    pub fuel_item: i32,
    pub fuel_stack: i32,
    /// `inventory.itemList`, in list order.
    pub items: Vec<BioItem>,
    /// The auto-saved sync vars (weaver ids 0, 1).
    pub stir_charge: f32,
    pub processed_fuel: f32,
    pub last_process_time: f32,
    pub stir_start_time: f32,
    /// `StirMount` (net id) and its mounted player, as the host keeps them.
    pub stir_mount: Option<u64>,
    pub mounted: Option<u64>,
    /// `Rust.Application.isLoadingSave`
    pub loading: bool,
    /// The items changed since the host last mirrored them.
    pub dirty: bool,
    /// `Item.MarkDirty` / `ItemContainer.MarkDirty` since the host last told the looters.
    pub marked: bool,
    /// Sync vars queued (`QueueSyncVar`), bit = weaver id.
    pub synced: u8,
    /// `ItemManager.Create`d fuel that merged into the stack: uids the host takes and drops.
    pub merged: u32,
}

impl Default for Biofuel {
    fn default() -> Self {
        Self {
            power_consumption: 2,
            process_interval: 36.0,
            calories_per_fuel: 40.0,
            fuel_per_stir: 150,
            waste_items: Vec::new(),
            fuel_item: -946369541,
            fuel_stack: 500,
            items: Vec::new(),
            stir_charge: 0.0,
            processed_fuel: 0.0,
            last_process_time: 0.0,
            stir_start_time: 0.0,
            stir_mount: None,
            mounted: None,
            loading: false,
            dirty: false,
            marked: false,
            synced: 0,
            merged: 0,
        }
    }
}

impl Biofuel {
    /// `inventory.GetSlot(i)`: the live item at position `i`.
    pub fn slot(&self, i: i32) -> Option<usize> {
        self.items.iter().position(|x| x.position == i && !x.removing)
    }

    pub fn item(&self, uid: u64) -> Option<usize> {
        self.items.iter().position(|x| x.uid == uid && !x.removing)
    }

    /// `StirCharge = v` (QueueSyncVar on a change).
    pub fn set_stir_charge(&mut self, v: f32) {
        if self.stir_charge.to_bits() != v.to_bits() {
            self.stir_charge = v;
            self.synced |= 1;
        }
    }

    /// `ProcessedFuel = v`
    pub fn set_processed_fuel(&mut self, v: f32) {
        if self.processed_fuel.to_bits() != v.to_bits() {
            self.processed_fuel = v;
            self.synced |= 2;
        }
    }
}

pub fn b(io: &Io, id: u64) -> &Biofuel {
    match &io.n(id).kind {
        Kind::Biofuel(x) => x,
        k => panic!("{id} is not a BiofuelGenerator: {k:?}"),
    }
}

pub fn bm(io: &mut Io, id: u64) -> &mut Biofuel {
    match &mut io.m(id).kind {
        Kind::Biofuel(x) => x,
        k => panic!("{id} is not a BiofuelGenerator: {k:?}"),
    }
}

/// `IsStirred()`
pub fn is_stirred(io: &Io, id: u64) -> bool {
    io.n(id).has(RESERVED1)
}

/// `IOEntity.IsPowered()`
pub fn is_powered(io: &Io, id: u64) -> bool {
    io.n(id).has(RESERVED8)
}

fn is_waste(x: &Biofuel, item: &BioItem) -> bool {
    x.waste_items.contains(&item.itemid)
}

/// port: BiofuelGenerator.IsOrganicMatter — waste, or food / compostable with calories (no
/// blueprint is: their definition is `blueprintbase`).
pub fn is_organic_matter(x: &Biofuel, item: &BioItem) -> bool {
    is_waste(x, item) || organic(item.food)
}

fn organic(food: Food) -> bool {
    food.organic_class && food.calories > 0.0
}

/// port: BiofuelGenerator.CanAcceptItem — fuel into slot 3, organic matter into 0–2.
pub fn accepts(waste: &[i32], fuel: i32, itemid: i32, food: Food, target: i32) -> bool {
    match target {
        OUTPUT_SLOT => itemid == fuel,
        t if t < OUTPUT_SLOT => waste.contains(&itemid) || organic(food),
        _ => false,
    }
}

/// port: BiofuelGenerator.GetFuelYield
pub fn get_fuel_yield(x: &Biofuel, item: &BioItem) -> f32 {
    if is_waste(x, item) {
        return 1.0;
    }
    let calories = item.food.calories;
    if calories <= 0.0 {
        return 0.0;
    }
    let n = calories / x.calories_per_fuel.max(1.0);
    if item.food.override_calories { n } else { n.max(1.0) }
}

/// port: BiofuelGenerator.GetProcessDuration
pub fn get_process_duration(x: &Biofuel, item: &BioItem) -> f32 {
    let n = get_fuel_yield(x, item).max(1.0);
    (x.process_interval * n).max(0.1)
}

/// port: BiofuelGenerator.OutputSpace
pub fn output_space(x: &Biofuel) -> i32 {
    match x.slot(OUTPUT_SLOT).map(|i| &x.items[i]) {
        None => x.fuel_stack,
        Some(s) if s.itemid != x.fuel_item => 0,
        Some(s) => (s.stackable - s.amount).max(0),
    }
}

/// port: BiofuelGenerator.CanProcessFood
pub fn can_process_food(io: &mut Io, id: u64) -> bool {
    traced(io, "BiofuelGenerator.CanProcessFood", Some(id), Vec::new, |io| {
        is_powered(io, id) && is_stirred(io, id) && b(io, id).processed_fuel < 0.9999 && output_space(b(io, id)) > 0
    })
}

/// port: BiofuelGenerator.GetPassthroughAmount — 1 on slot 0 while powered and needing a stir.
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "BiofuelGenerator.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        i32::from(slot == 0 && is_powered(io, id) && io.n(id).has(RESERVED4))
    })
}

/// port: BiofuelGenerator.DesiredPower — none unless cooking.
pub fn desired_power(io: &mut Io, id: u64, input: i32) -> i32 {
    traced(io, "BiofuelGenerator.DesiredPower", Some(id), || vec![("inputIndex", int(input))], |io| {
        if io.n(id).has(RESERVED3) { base::desired_power(io, id, input) } else { 0 }
    })
}

/// port: BiofuelGenerator.UpdateHasPower
pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    let args = || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))];
    traced(io, "BiofuelGenerator.UpdateHasPower", Some(id), args, |io| {
        base::update_has_power(io, id, amount, slot);
        update_processing_progress(io, id);
    })
}

/// port: BiofuelGenerator.UpdateProcessingProgress — the food items' Cooking flags, then
/// Finished (Reserved5), Cooking (Reserved3) and NeedsStir (Reserved4); a NeedsStir change
/// re-runs the outputs.
pub fn update_processing_progress(io: &mut Io, id: u64) {
    traced(io, "BiofuelGenerator.UpdateProcessingProgress", Some(id), Vec::new, |io| {
        let can = can_process_food(io, id);
        let had_stir = io.n(id).has(RESERVED4);
        let x = bm(io, id);
        let mut food = false;
        for i in 0..OUTPUT_SLOT {
            let Some(k) = x.slot(i) else { continue };
            let organic = x.items[k].amount > 0 && is_organic_matter(x, &x.items[k]);
            food |= organic;
            let cooking = can && organic;
            let it = &mut x.items[k];
            if (it.flags & COOKING != 0) != cooking {
                it.flags ^= COOKING;
                x.dirty = true;
                x.marked = true;
            }
        }
        let finished = !food && x.slot(OUTPUT_SLOT).map(|k| &x.items[k]).is_some_and(|s| s.itemid == x.fuel_item && s.amount > 0);
        let stirred = is_stirred(io, id);
        io.flags_scope(id, Some(Send::Update), |io| {
            let n = io.m(id);
            n.set(RESERVED5, finished);
            n.set(RESERVED3, food && can);
            n.set(RESERVED4, food && !stirred);
        });
        if had_stir != io.n(id).has(RESERVED4) {
            base::mark_dirty(io, id);
        }
    })
}

