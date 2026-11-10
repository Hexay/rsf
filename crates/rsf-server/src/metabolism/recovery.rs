//! The tail of `PlayerMetabolism.RunMetabolism`: radiation, pending-health recovery, oxygen.

use bevy_ecs::prelude::*;

use super::environment::{radiation_level, water_factor};
use super::update::{heal, health, value};
use crate::combat::state::PLAYER_MAX_HEALTH;

/// `radiation_level` from the zones (`server.radiation` on, no modifiers; a god's is cleared),
/// `pending_health` healing 1 hp/s, oxygen towards `AirFactor`.
pub(super) fn run_radiation_and_recovery(world: &mut World, e: Entity, delta: f32, god: bool) {
    if god {
        let mut m = super::get_mut(world, e);
        if m.radiation_level.value > 0.0 {
            m.radiation_level.value = 0.0;
            m.radiation_poison.value = 0.0;
        }
    } else {
        let level = radiation_level(world, e);
        let mut m = super::get_mut(world, e);
        m.radiation_level.value = level;
        if m.radiation_level.value > 0.0 {
            let v = m.radiation_level.value;
            m.radiation_poison.add(v * delta);
        }
    }
    let pending = value(world, e, |m| m.pending_health.value);
    if pending > 0.0 {
        let amount = (delta * 1.0).min(pending);
        heal(world, e, amount);
        let full = health(world, e) / PLAYER_MAX_HEALTH == 1.0;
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
