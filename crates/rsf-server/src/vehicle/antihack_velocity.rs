//! `AntiHackVelocity` of the vehicles whose override follows from their speed: how far a hit may be from a moving one
//! (`entity::bounds::antihack_velocity`).

use bevy_ecs::prelude::*;

use super::engine::Engine;
use crate::combat::health_port::health_fraction;
use crate::deployable::ctx::is;

/// The override of `e`, or `None` for a type whose own is elsewhere.
pub fn of(world: &World, e: Entity) -> Option<f32> {
    if is(world, e, "RidableHorse") {
        return Some(horse(world, e));
    }
    if is(world, e, "TrainCar") {
        return Some(rsf_vehicle::complete_train::TRAINCAR_MAX_SPEED);
    }
    let share = if is(world, e, "BatteringRam") {
        1.2
    } else if ["BaseModularVehicle", "Bike", "MagnetCrane", "Snowmobile"].iter().any(|t| is(world, e, t)) {
        1.3
    } else {
        return None;
    };
    Some((max_forward_speed(world, e) * share).max(30.0))
}

/// port: RidableHorse.AntiHackVelocity
/// TODO(exact): GetTopSpeed's HorseGallopSpeed modifier
#[crate::probe::hit]
fn horse(world: &World, e: Entity) -> f32 {
    world.get::<Engine>(e).map(|v| v.0.horse).unwrap_or_default().top_speed() * 1.3
}

/// The virtual `GetMaxForwardSpeed`; 0 without a model.
fn max_forward_speed(world: &World, e: Entity) -> f32 {
    let Some(Engine(v)) = world.get::<Engine>(e) else { return 0.0 };
    let mass = v.car.body.mass;
    let fields = super::prefab(world, e).and_then(|p| p.fields.vehicle.as_ref()?.car.as_ref());
    if let Some(ram) = fields.and_then(|f| f.ram) {
        ram.max_forward_speed
    } else if let Some(tune) = fields.and_then(|f| f.bike.as_ref()) {
        rsf_vehicle::bike_port::max_forward_speed(tune, health_fraction(world, e), v.flags, mass)
    } else if let Some(tune) = fields.and_then(|f| f.snow.as_ref()) {
        rsf_vehicle::snowmobile::max_forward_speed(tune, health_fraction(world, e), mass)
    } else if is(world, e, "MagnetCrane") {
        rsf_vehicle::crane_port::crane_max_forward_speed()
    } else {
        rsf_vehicle::ground_parts::car_max_forward_speed(rsf_vehicle::car::max_drive_force(v), v.car.total_mass)
    }
}
