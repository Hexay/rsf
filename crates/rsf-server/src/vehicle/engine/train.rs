//! Train engines (workcart, locomotive) on crate rsf-vehicle's `train` (docs/server/VEHICLES.md
//! § Trains): the model from the prefab and the save, the hazard check invoke, the dismount hook.

use bevy_ecs::prelude::*;
use rsf_vehicle::Vehicle;
use rsf_vehicle::train::Train;

use crate::entity::invoke_handler;
use crate::persist::load::SavedRecord;
use crate::truth::vehicle_engine::EngineFields;

/// The `CheckForHazards` invoke's handler key.
pub const HAZARDS: &str = "TrainEngine.CheckForHazards";

/// port: TrainEngine.InitShared's controller (1 s startup on the prefab's `engineStartupTime`) and
/// `Load`'s throttle; the body's mass is not in the truth dump, so the track speed is the body's
/// (`Env::pinned_track_speed`).
#[crate::probe::hit]
pub fn model(world: &World, e: Entity, f: &EngineFields) -> Train {
    let saved = world.get::<SavedRecord>(e).and_then(|r| r.0.train_engine.as_ref().map(|t| t.throttle_setting));
    Train {
        throttle: saved.unwrap_or(rsf_vehicle::train::ZERO),
        idle_fuel_per_sec: f.idle_fuel_per_sec,
        max_fuel_per_sec: f.max_fuel_per_sec,
        engine_force: f.engine_force,
        max_speed: f.max_speed,
        slowed_max_vel: f.slowed_max_vel,
        health_fraction: 1.0,
        ..Default::default()
    }
}

/// The live `healthFraction` before a model call.
pub fn refresh(world: &World, e: Entity, v: &mut Vehicle) {
    let max = crate::clocks::decay::max_health(world, e);
    if max > 0.0 {
        v.train.health_fraction = crate::combat::state::health(world, e) / max;
    }
}

/// `InvokeRandomized(CheckForHazards, 0, 1, 0.1)` / `CancelInvoke` (lockstep's handler only).
pub fn schedule_hazards(world: &mut World, e: Entity, on: bool) {
    if on {
        invoke_handler::invoke_randomized(world, e, HAZARDS, 0.0, 1.0, 0.1);
    } else {
        invoke_handler::cancel_invoke(world, e, HAZARDS);
    }
}

/// port: TrainEngine.CheckForHazards (the invoke).
#[crate::probe::hit]
pub fn check_for_hazards(world: &mut World, e: Entity) {
    super::with_engine(world, e, |env, v| rsf_vehicle::train::check_for_hazards(env, v));
}

/// port: TrainEngine.PlayerDismounted
#[crate::probe::hit]
pub fn player_dismounted(world: &mut World, e: Entity) {
    super::with_engine(world, e, |env, v| rsf_vehicle::train::player_dismounted(env, v));
}
