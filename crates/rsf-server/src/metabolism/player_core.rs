//! `PlayerMetabolism` under the player's modifiers: core temperature limits, calorie room, `ApplyChange`.

use bevy_ecs::prelude::*;

use super::{Kind, Metabolism};
use crate::modifiers::Type;

fn modifiers(world: &World, player: Entity) -> Option<&crate::modifiers::PlayerModifiers> {
    crate::modifiers::get(world, player)
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "calories.bonusMax",
        read: |w, e| w.get::<Metabolism>(e).map(|m| crate::vector::Leaf::to_v(&m.calories.bonus_max, w)),
        set: Some(|w, e, v| {
            let bonus = crate::vector::Leaf::from_json(v, w)?;
            w.get_mut::<Metabolism>(e).ok_or("no Metabolism")?.calories.bonus_max = bonus;
            Ok(())
        }),
    }
}

/// port: PlayerMetabolism.GetCoreTempAdjustment
#[crate::probe::hit]
pub fn get_core_temp_adjustment(world: &World, player: Entity) -> f32 {
    let Some(m) = modifiers(world, player) else { return 0.0 };
    0.0 + m.get_value(Type::WARMING, 0.0) + m.get_value(Type::COOLING, 0.0)
}

/// port: PlayerMetabolism.GetCoreTempMin
#[crate::probe::hit]
pub fn get_core_temp_min(world: &World, player: Entity, metabolism: &Metabolism) -> f32 {
    let min = metabolism.temperature.min;
    modifiers(world, player).map_or(min, |m| m.get_value(Type::CORE_TEMPERATURE_MIN_ADJUSTMENT, min))
}

/// port: PlayerMetabolism.GetCoreTempMax
#[crate::probe::hit]
pub fn get_core_temp_max(world: &World, player: Entity, metabolism: &Metabolism) -> f32 {
    let max = metabolism.temperature.max;
    modifiers(world, player).map_or(max, |m| m.get_value(Type::CORE_TEMPERATURE_MAX_ADJUSTMENT, max))
}

/// port: PlayerMetabolism.GetMaxCalories
#[crate::probe::hit]
pub fn get_max_calories(world: &World, player: Entity, metabolism: &Metabolism) -> f32 {
    let c = &metabolism.calories;
    let a = modifiers(world, player).map_or(0.0, |m| c.max * m.get_value(Type::HUNGER_CAPACITY, 0.0));
    c.max + a.max(c.value - c.max)
}

/// port: PlayerMetabolism.RefreshCalorieCapacity
#[crate::probe::hit]
pub fn refresh_calorie_capacity(world: &mut World, player: Entity) {
    super::get_mut(world, player);
    let Some(max) = world.get::<Metabolism>(player).map(|m| get_max_calories(world, player, m)) else { return };
    let c = &mut super::get_mut(world, player).into_inner().calories;
    c.bonus_max = max - c.max;
}

/// port: PlayerMetabolism.ApplyChange
#[crate::probe::hit]
pub fn apply_change(world: &mut World, player: Entity, kind: Kind, amount: f32) {
    if kind == Kind::Calories {
        refresh_calorie_capacity(world, player);
    }
    let mut m = super::get_mut(world, player);
    if let Some(a) = m.find(kind) {
        a.add(amount);
        m.dirty = true;
    }
}
