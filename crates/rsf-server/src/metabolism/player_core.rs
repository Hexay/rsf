//! PlayerMetabolism's modifier-adjusted limits (breadth pass, unwired).

use bevy_ecs::prelude::*;

use super::Metabolism;

/// `Modifier.ModifierType` values these read.
const WARMING: i32 = 8;
const COOLING: i32 = 9;
const CORE_TEMPERATURE_MIN_ADJUSTMENT: i32 = 10;
const CORE_TEMPERATURE_MAX_ADJUSTMENT: i32 = 11;
const HUNGER_CAPACITY: i32 = 27;

fn modifiers(world: &World, player: Entity) -> Option<&crate::modifiers::PlayerModifiers> {
    crate::modifiers::get(world, player)
}

/// port: PlayerMetabolism.GetCoreTempAdjustment
#[crate::probe::hit]
pub fn get_core_temp_adjustment(world: &World, player: Entity) -> f32 {
    let Some(m) = modifiers(world, player) else { return 0.0 };
    0.0 + m.get_value(WARMING, 0.0) + m.get_value(COOLING, 0.0)
}

/// port: PlayerMetabolism.GetCoreTempMin
#[crate::probe::hit]
pub fn get_core_temp_min(world: &World, player: Entity, metabolism: &Metabolism) -> f32 {
    let min = metabolism.temperature.min;
    modifiers(world, player).map_or(min, |m| m.get_value(CORE_TEMPERATURE_MIN_ADJUSTMENT, min))
}

/// port: PlayerMetabolism.GetCoreTempMax
#[crate::probe::hit]
pub fn get_core_temp_max(world: &World, player: Entity, metabolism: &Metabolism) -> f32 {
    let max = metabolism.temperature.max;
    modifiers(world, player).map_or(max, |m| m.get_value(CORE_TEMPERATURE_MAX_ADJUSTMENT, max))
}

/// port: PlayerMetabolism.GetMaxCalories
#[crate::probe::hit]
pub fn get_max_calories(world: &World, player: Entity, metabolism: &Metabolism) -> f32 {
    let c = &metabolism.calories;
    let a = modifiers(world, player).map_or(0.0, |m| c.max * m.get_value(HUNGER_CAPACITY, 0.0));
    c.max + a.max(c.value - c.max)
}
