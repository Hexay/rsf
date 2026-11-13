//! `Kayak`'s server side: `ServerInit`'s invokes and `BoatDecay` (the model: `rsf_vehicle::kayak`).

use bevy_ecs::prelude::*;

use super::Engine;
use crate::entity::invoke_handler::invoke_randomized;

pub const DECAY: &str = "Kayak.BoatDecay";
pub const LOW_PRIORITY: &str = "Kayak.LowPriorityCheck";
/// `motorrowboat.decaystartdelayminutes` (Kayak passes MotorRowboat's convars).
const DECAY_START_DELAY_MINUTES: f32 = 45.0;

/// port: Kayak.ServerInit — `InvokeRandomized(BoatDecay, Random.Range(30, 60), 60, 6)` and
/// `InvokeRandomized(LowPriorityCheck, 0, 5, 2.5)`; `timeSinceLastUsed = 0` is the model's
/// (`engine::server_init`). LowPriorityCheck's buoyancy priority is the engine's: cadence only.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let first = crate::rand::unpinned_range(world, "Kayak.ServerInit", 30.0, 60.0);
    invoke_randomized(world, e, DECAY, first, 60.0, 6.0);
    invoke_randomized(world, e, LOW_PRIORITY, 0.0, 5.0, 2.5);
}

/// port: Kayak.BoatDecay → BaseBoat.WaterVehicleDecay(this, 60, timeSinceLastUsed, MotorRowboat's
/// minutes, preventDecayIndoors: true).
#[crate::probe::hit]
pub fn boat_decay(world: &mut World, e: Entity) {
    let now = crate::determinism::start::time(world);
    let max = crate::clocks::decay::max_health(world, e);
    let frac = if max > 0.0 { crate::combat::state::health(world, e) / max } else { 0.0 };
    let Some(en) = world.get::<Engine>(e) else { return };
    if rsf_vehicle::kayak::decay_due(&en.0, now, frac, DECAY_START_DELAY_MINUTES) {
        let outside = crate::privilege::outside::is_outside(world, e);
        crate::clocks::decay::water_vehicle_decay(world, e, outside);
    }
}
