//! `FoodSpoilingWorkQueue.RefreshRefrigeration` and its inputs: the holder's `IFoodSpoilModifier`
//! (Fridge, VendingMachine) and the arctic biome.

use bevy_ecs::prelude::*;

use crate::deployable::rentable::machine;
use crate::entity::{Networkable, Transform};
use crate::item::Item;
use crate::populate::Spawner;
use crate::truth::Prefabs;

/// `TerrainBiome.ARCTIC`.
const ARCTIC: i32 = 8;
/// `Item.Flag.Refrigerated` / `InRefrigeratedContainer`.
pub const REFRIGERATED: i32 = 0x40;
pub const IN_REFRIGERATED_CONTAINER: i32 = 0x80;
/// `Server.creamSeparationHours` (4) in seconds: `ItemModConditionRefrigeratedTime.RequiredSeconds`.
const CREAM_SECONDS: f32 = 4.0 * 60.0 * 60.0;
/// Fridge / VendingMachine `PoweredFoodSpoilageRateMultiplier` field default.
const POWERED_MULTIPLIER: f32 = 0.1;

/// Where a food item sits: its container owner's spoil multiplier (`None`: no
/// `IFoodSpoilModifier`, or a nested container, whose `entityOwner` is null) and the arctic.
#[derive(Debug, Clone, Copy, Default)]
pub struct Cold {
    pub modifier: Option<f32>,
    pub arctic: bool,
}

impl Cold {
    /// An item directly in a container of `e`.
    pub(super) fn at(world: &World, e: Entity) -> Self {
        Self { modifier: spoil_modifier(world, e), arctic: arctic(world, e) }
    }

    /// An item in another item's contents under the same holder.
    pub fn nested(self) -> Self {
        Self { modifier: None, ..self }
    }
}

/// `TerrainMeta.BiomeMap.GetBiome(pos, Arctic) > 0`: food there does not spoil.
fn arctic(world: &World, e: Entity) -> bool {
    let (Some(s), Some(t)) = (world.get_resource::<Spawner>(), world.get::<Transform>(e)) else {
        return false;
    };
    let l = s.layers();
    l.biome.biome(l.normalize(t.position.x), l.normalize(t.position.z), ARCTIC) > 0.0
}

/// port: Fridge.GetSpoilMultiplier — port: VendingMachine.GetSpoilMultiplier; `None` for a holder
/// that is neither.
#[crate::probe::hit]
fn spoil_modifier(world: &World, e: Entity) -> Option<f32> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    let p = world.get_resource::<Prefabs>()?.get(id)?;
    if !p.is("Fridge") && !p.is("VendingMachine") {
        return None;
    }
    Some(if p.is(machine::CLASS) { machine::get_spoil_multiplier(world, e) } else { by_power(world, e) })
}

/// `IsPowered() ? PoweredFoodSpoilageRateMultiplier : 1`
pub fn by_power(world: &World, e: Entity) -> f32 {
    if crate::emit::live::getters::io_is_powered(world, e) { powered_rate(world, e) } else { 1.0 }
}

pub fn powered_rate(world: &World, e: Entity) -> f32 {
    let field = crate::deployable::ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("PoweredFoodSpoilageRateMultiplier")?.as_f64());
    field.map_or(POWERED_MULTIPLIER, |v| v as f32)
}

/// port: FoodSpoilingWorkQueue.RefreshRefrigeration — `(spoilMultiplier, inRefrigeratedContainer,
/// flags changed)`; a change is vanilla's `MarkDirty`.
#[crate::probe::hit]
fn refresh_refrigeration(item: &mut Item, cold: Cold) -> (f32, bool, bool) {
    let in_fridge = cold.modifier.is_some_and(|m| m < 1.0);
    let mut mult = cold.modifier.unwrap_or(1.0);
    if mult > 0.0 && cold.arctic {
        mult = 0.0;
    }
    let flag = mult != 1.0;
    let changed = item.has_flag(REFRIGERATED) != flag || item.has_flag(IN_REFRIGERATED_CONTAINER) != in_fridge;
    if changed {
        item.flags = (item.flags & !(REFRIGERATED | IN_REFRIGERATED_CONTAINER)) | if flag { REFRIGERATED } else { 0 } | if in_fridge { IN_REFRIGERATED_CONTAINER } else { 0 };
    }
    (mult, in_fridge, changed)
}

/// port: ItemModConditionRefrigeratedTime.AddRefrigeratedTime — true when the item just became
/// ready (its `MarkDirty`).
#[crate::probe::hit]
fn add_refrigerated_time(item: &mut Item, seconds: f32) -> bool {
    let Some(d) = item.instance_data.as_mut().filter(|_| seconds > 0.0) else { return false };
    let was = d.refrigerated_seconds >= CREAM_SECONDS;
    d.refrigerated_seconds += seconds;
    !was && d.refrigerated_seconds >= CREAM_SECONDS
}

/// `RefreshRefrigeration` alone; true when the flags changed.
pub(super) fn refresh(item: &mut Item, cold: Cold) -> bool {
    refresh_refrigeration(item, cold).2
}

/// What a deduction did: the item was marked dirty / it just reached 0 (the caller swaps it,
/// `spoil_swap`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Deducted {
    pub dirty: bool,
    pub spoiled: bool,
}

/// port: FoodSpoilingWorkQueue.DeductTimeFromFoodItem, up to the swap. `setDirty` marks only an
/// item without instance data.
#[crate::probe::port(ent = None, user = None, tag = "ItemModFoodSpoiling+FoodSpoilingWorkQueue.DeductTimeFromFoodItem")]
pub fn deduct(item: &mut Item, cold: Cold, time_to_apply: f32, set_dirty: bool) -> Deducted {
    let Some(before) = item.instance_data.as_ref().map(|d| d.data_float) else {
        return Deducted { dirty: set_dirty, spoiled: false };
    };
    let (mult, in_fridge, mut dirty) = refresh_refrigeration(item, cold);
    if in_fridge {
        dirty |= add_refrigerated_time(item, time_to_apply);
    }
    let Some(d) = item.instance_data.as_mut() else { return Deducted { dirty, spoiled: false } };
    // Mono evaluates `dataFloat -= timeToApply * spoilMultiplier` in double, one rounding
    d.data_float = (d.data_float as f64 - time_to_apply as f64 * mult as f64) as f32;
    Deducted { dirty, spoiled: d.data_float <= 0.0 && before > 0.0 }
}
