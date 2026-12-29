//! The tail of `PlayerMetabolism.RunMetabolism`: radiation, pending-health recovery, oxygen.

use bevy_ecs::prelude::*;

use super::environment::{radiation_level, water_factor};
use super::radiation::radiation_protection;
use super::update::{heal, value};
use crate::modifiers::Type;
use crate::world::statics_port::get_radiation_after_protection;

fn modifier(world: &World, e: Entity, kind: i32) -> f32 {
    crate::modifiers::get(world, e).map_or(0.0, |m| m.get_value(kind, 0.0))
}

/// `radiation_level` from the zones and darts (`server.radiation` on; a god's is cleared),
/// `pending_health` healing 1 hp/s times the booster, oxygen towards `AirFactor`.
pub(super) fn run_radiation_and_recovery(world: &mut World, e: Entity, delta: f32, god: bool) {
    if god {
        let mut m = super::get_mut(world, e);
        if m.radiation_level.value > 0.0 {
            m.radiation_level.value = 0.0;
            m.radiation_poison.value = 0.0;
        }
    } else {
        let dart = modifier(world, e, Type::RADIATION);
        let level = radiation_level(world, e) + get_radiation_after_protection(dart, radiation_protection(world, e));
        let mut m = super::get_mut(world, e);
        m.radiation_level.value = level;
        if m.radiation_level.value > 0.0 {
            let v = m.radiation_level.value;
            m.radiation_poison.add(v * delta);
        }
    }
    let pending = value(world, e, |m| m.pending_health.value);
    if pending > 0.0 {
        let boost = 1.0 + modifier(world, e, Type::METABOLISM_BOOSTER);
        let amount = (delta * boost).min(pending);
        heal(world, e, amount);
        let full = crate::combat::health_port::health_fraction(world, e) == 1.0;
        let mut m = super::get_mut(world, e);
        if full {
            m.pending_health.value = 0.0;
        } else {
            m.pending_health.subtract(amount);
        }
    }
    move_oxygen(world, e, delta);
}

/// RunMetabolism's last step, connected or not: oxygen towards `AirFactor` (fully under water, no air).
pub(super) fn move_oxygen(world: &mut World, e: Entity, delta: f32) {
    let air = if water_factor(world, e) >= 1.0 { 0.0 } else { 1.0 };
    let mut m = super::get_mut(world, e);
    let rate = if air > m.oxygen.value { 1.0 } else { 0.1 };
    m.oxygen.move_towards(air, delta * rate);
}
