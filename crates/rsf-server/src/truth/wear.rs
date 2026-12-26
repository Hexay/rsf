//! A wearable's `ItemModWearable` as `BasePlayer.UpdateMoveSpeedFromClothing` and
//! `PlayerInventory.GetIdealPickupContainer` read it, its `ItemModBackpack` volume, and an armour
//! insert's `ItemModArmorInsert.SpeedReduction` (items.json components).

use serde_json::{Map, Value};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wear {
    pub blocks_aiming: bool,
    pub blocks_equipping: bool,
    /// `preventsMounting` (BaseMountable.ClothingBlocksMounting).
    pub prevents_mounting: bool,
    pub accuracy_bonus: f32,
    pub egg_vision: f32,
    pub weight: f32,
    /// `movementProperties` verbatim (`ClothingMovementProperties:<asset>`), if any.
    pub movement: Option<String>,
    /// Has an `ItemModContainerArmorSlot` (its inserts' speed reductions add up).
    pub armor_slot: bool,
    pub equip_on_pickup: bool,
    /// `emissive`: a head lamp (BasePlayer.LightToggle).
    pub emissive: bool,
    /// `ItemModBackpack.containerVolumeWhenFilled`.
    pub backpack_filled_volume: Option<i32>,
}

fn of<'a>(components: &'a [Map<String, Value>], ty: &str) -> Option<&'a Map<String, Value>> {
    components.iter().find(|c| c.get("$type").and_then(Value::as_str) == Some(ty))
}

pub fn parse(components: &[Map<String, Value>]) -> Option<Wear> {
    let w = of(components, "ItemModWearable")?;
    let b = |k: &str| w.get(k).and_then(Value::as_bool).unwrap_or(false);
    let f = |k: &str| w.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let movement = w.get("movementProperties").and_then(Value::as_str).map(str::to_owned);
    Some(Wear {
        blocks_aiming: b("blocksAiming"),
        blocks_equipping: b("blocksEquipping"),
        prevents_mounting: b("preventsMounting"),
        accuracy_bonus: f("accuracyBonus"),
        egg_vision: f("eggVision"),
        weight: f("weight"),
        movement,
        armor_slot: of(components, "ItemModContainerArmorSlot").is_some(),
        equip_on_pickup: b("equipOnPickup"),
        emissive: b("emissive"),
        backpack_filled_volume: of(components, "ItemModBackpack").and_then(|c| c.get("containerVolumeWhenFilled")?.as_i64()).map(|v| v as i32),
    })
}

/// `ItemModArmorInsert.SpeedReduction`.
pub fn insert_speed(components: &[Map<String, Value>]) -> Option<f32> {
    of(components, "ItemModArmorInsert")?.get("SpeedReduction").and_then(Value::as_f64).map(|x| x as f32)
}
