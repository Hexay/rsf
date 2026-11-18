//! `FoodSpoilingWorkQueue.RefreshRefrigeration` and its inputs: the holder's `IFoodSpoilModifier`
//! (Fridge, VendingMachine) and the arctic biome.

use bevy_ecs::prelude::*;

use crate::entity::{Networkable, Transform};
use crate::item::Item;
use crate::populate::Spawner;
use crate::truth::Prefabs;

/// `TerrainBiome.ARCTIC`.
const ARCTIC: i32 = 8;
/// `Item.Flag.Refrigerated` / `InRefrigeratedContainer`.
const REFRIGERATED: i32 = 0x40;
const IN_REFRIGERATED_CONTAINER: i32 = 0x80;
/// `Server.creamSeparationHours` (4) in seconds: `ItemModConditionRefrigeratedTime.RequiredSeconds`.
const CREAM_SECONDS: f32 = 4.0 * 60.0 * 60.0;
/// Fridge / VendingMachine `PoweredFoodSpoilageRateMultiplier` field default.
const POWERED_MULTIPLIER: f32 = 0.1;

/// Where a food item sits: its container owner's spoil multiplier (`None`: no
/// `IFoodSpoilModifier`, or a nested container, whose `entityOwner` is null) and the arctic.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Cold {
    modifier: Option<f32>,
    arctic: bool,
}

impl Cold {
    /// An item directly in a container of `e`.
    pub(super) fn at(world: &World, e: Entity) -> Self {
        Self { modifier: spoil_modifier(world, e), arctic: arctic(world, e) }
    }

    /// An item in another item's contents under the same holder.
    pub(super) fn nested(self) -> Self {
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
    if !crate::base::flags::has(world, e, crate::base::flags::RESERVED8) {
        return Some(1.0);
    }
    let field = p.io.as_ref().and_then(|m| m.get("PoweredFoodSpoilageRateMultiplier")?.as_f64());
    Some(field.map_or(POWERED_MULTIPLIER, |v| v as f32))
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
pub(super) struct Deducted {
    pub dirty: bool,
    pub spoiled: bool,
}

/// port: FoodSpoilingWorkQueue.DeductTimeFromFoodItem, up to the swap. `setDirty` marks only an
/// item without instance data.
#[crate::probe::port(ent = None, user = None, tag = "ItemModFoodSpoiling+FoodSpoilingWorkQueue.DeductTimeFromFoodItem")]
pub(super) fn deduct(item: &mut Item, cold: Cold, time_to_apply: f32, set_dirty: bool) -> Deducted {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::truth::ItemDefinition;

    #[test]
    fn a_powered_fridge_stops_spoiling_and_counts_chilled_time() {
        let mut item = Item::new(1, &ItemDefinition { spoil_hours: Some(1.0), ..Default::default() }, 1, 0);
        let fridge = Cold { modifier: Some(0.0), arctic: false };
        assert!(deduct(&mut item, fridge, 10.0, false).dirty);
        assert_eq!(item.flags & (REFRIGERATED | IN_REFRIGERATED_CONTAINER), REFRIGERATED | IN_REFRIGERATED_CONTAINER);
        let d = item.instance_data.as_ref().unwrap();
        assert_eq!((d.data_float, d.refrigerated_seconds), (3600.0, 10.0));
        assert!(deduct(&mut item, Cold { modifier: Some(1.0), arctic: false }, 2.0, false).dirty);
        assert_eq!(item.flags & (REFRIGERATED | IN_REFRIGERATED_CONTAINER), 0);
        assert!(!deduct(&mut item, Cold { modifier: Some(0.1), arctic: false }.nested(), 0.5, false).dirty);
        assert_eq!(item.instance_data.as_ref().unwrap().data_float, 3597.5);
    }

    #[test]
    fn food_spoils_once_when_it_crosses_zero() {
        let mut item = Item::new(1, &ItemDefinition { spoil_hours: Some(1.0), ..Default::default() }, 1, 0);
        assert!(!deduct(&mut item, Cold::default(), 3599.0, false).spoiled);
        assert!(deduct(&mut item, Cold::default(), 1.0, false).spoiled);
        assert!(!deduct(&mut item, Cold::default(), 1.0, false).spoiled);
    }

    #[test]
    fn set_dirty_marks_only_an_item_without_instance_data() {
        let mut item = Item::new(1, &ItemDefinition { spoil_hours: Some(1.0), ..Default::default() }, 1, 0);
        assert!(!deduct(&mut item, Cold::default(), 3600.0 * 0.5, true).dirty, "IL: brfalse instanceData → setDirty");
        item.instance_data = None;
        assert!(deduct(&mut item, Cold::default(), 1.0, true).dirty);
    }
}
