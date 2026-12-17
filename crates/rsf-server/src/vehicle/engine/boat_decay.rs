//! `MotorRowboat.BoatDecay` on the boat model, and the boat decay fields vectors set. A replay's
//! recorded decay runs past the gate instead (`clocks::decay`, which also holds WaterVehicleDecay).

use bevy_ecs::prelude::*;
use rsf_vehicle::{Kind, Vehicle};

use super::Engine;
use crate::clocks::decay::{BOAT_DECAY_TICK, boat_minutes, water_vehicle_decay};

/// `BaseBoat.preventDecayIndoors` (prefab).
pub fn prevent_decay_indoors(world: &World, e: Entity) -> bool {
    crate::vehicle::prefab(world, e).and_then(|i| i.fields.vehicle.as_ref()).is_some_and(|v| v.prevent_decay_indoors)
}

fn rowboat(world: &World, e: Entity) -> Option<&Vehicle> {
    world.get::<Engine>(e).map(|en| &en.0).filter(|v| matches!(v.kind, Kind::Rowboat | Kind::Rhib))
}

/// port: MotorRowboat.ServerInit — after BaseBoat's (`timeSinceLastUsedFuel = 0` is the model's):
/// `InvokeRandomized(BoatDecay, Random.Range(30, 60), 60, 6)`: cadence only on lockstep's handler (a
/// loaded boat's is `determinism::start`'s table); the decay itself is [`boat_decay`]'s model.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let first = crate::rand::range(world, "MotorRowboat.ServerInit", 30.0, 60.0);
    crate::entity::invoke_handler::invoke_randomized(world, e, DECAY, first, 60.0, 6.0);
}

pub const DECAY: &str = "MotorRowboat.BoatDecay";

/// port: MotorRowboat.BoatDecay — none while `IsDying` (Broken), else `WaterVehicleDecay(this, 60,
/// timeSinceLastUsedFuel, motorrowboat's decay convars, preventDecayIndoors)`.
#[crate::probe::hit]
pub fn boat_decay(world: &mut World, e: Entity) {
    if crate::vehicle::boat_load::is_dying(world, e) {
        return;
    }
    let Some(last_used_fuel) = rowboat(world, e).map(|v| v.boat.last_used_fuel) else { return };
    let since = crate::determinism::start::time(world) - last_used_fuel;
    let m = boat_minutes(world, "motorrowboat");
    let prevent = prevent_decay_indoors(world, e);
    water_vehicle_decay(world, e, BOAT_DECAY_TICK, since, m.outside, m.deep, m.start_delay, prevent);
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "preventDecayIndoors",
        read: |w, e| crate::vehicle::prefab(w, e).filter(|i| i.is("BaseBoat")).map(|_| crate::probe::V::Bool(prevent_decay_indoors(w, e))),
        set: None,
    }
}

crate::probe::inventory::submit! {
    // a TimeSince: the Time.time it was zeroed at
    crate::watch::Field {
        path: "timeSinceLastUsedFuel",
        read: |w, e| rowboat(w, e).map(|v| crate::probe::V::F32(v.boat.last_used_fuel)),
        set: Some(|w, e, v| {
            let t = <f32 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
            rowboat(w, e).ok_or("no boat model")?;
            w.get_mut::<Engine>(e).ok_or("no boat model")?.0.boat.last_used_fuel = t;
            Ok(())
        }),
    }
}
