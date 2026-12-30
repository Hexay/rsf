//! Read-outs of a vehicle's model for update RPCs and dumps: driving inputs, a bike's fuel and
//! sprint, a submarine's inputs.

use bevy_ecs::prelude::*;
use rsf_vehicle::Kind;

use super::Engine;
use super::env::WorldEnv;
use crate::base::flags;
use crate::entity::Networkable;

/// `GetThrottleInput`, `GetBrakeInput` and the steer input (a car's `GetSteerInput`, else `_steer`),
/// with a car's `GetHandbrakeInput`; `None` for a vehicle without an engine model.
pub fn driving_inputs(world: &mut World, e: Entity) -> Option<([f32; 3], bool)> {
    use rsf_vehicle::car;
    let mut v = world.get::<Engine>(e)?.0.clone();
    v.flags = flags::get(world, e);
    let env = &mut WorldEnv::new(world, e);
    Some(match v.kind {
        Kind::ModularCar => ([car::get_throttle_input(env, &v), car::get_brake_input(env, &v), car::get_steer_input(env, &v)], car::get_handbrake_input(env, &v)),
        #[cfg(feature = "physx")]
        Kind::Catapult | Kind::Ballista | Kind::SiegeTower => ([0.0, super::siege::brake_input(&v), 0.0], false),
        Kind::Train | Kind::Horse => ([0.0; 3], false),
        Kind::Dpv => ([rsf_vehicle::dpv::throttle_input(&v), 0.0, v.sub.rudder], false),
        Kind::Ram => ([rsf_vehicle::ram::throttle_input(&v), v.ride.brake, v.ride.steer], false),
        Kind::Crane => ([v.crane.throttle_input, v.crane.brake_input, v.crane.steer_input], v.crane.handbrake_on),
        _ => ([rsf_vehicle::ride::throttle_input(&v), v.ride.brake, v.ride.steer], false),
    })
}

/// port: Bike.GetFuelFraction — rsf_vehicle's, on the bike's live tank.
#[crate::probe::hit]
pub fn bike_fuel_fraction(world: &mut World, e: Entity) -> Option<f32> {
    let mut v = world.get::<Engine>(e)?.0.clone();
    let tank = crate::vehicle::loot::fuel_storage(world, e);
    v.fuel.tank = tank.and_then(|t| world.get::<Networkable>(t)).map(|n| n.id.0);
    Some(rsf_vehicle::ground::bike_fuel_fraction(&mut WorldEnv::new(world, e), &v))
}

/// `(GetFuelFraction(), SprintPercentRemaining)` for the bike's update RPC.
pub fn bike_fuel_and_sprint(world: &mut World, e: Entity) -> Option<(f32, f32)> {
    let sprint = world.get::<Engine>(e)?.0.ride.sprint_left;
    Some((bike_fuel_fraction(world, e)?, sprint))
}

/// A submarine's `[RudderInput, ThrottleInput, UpDownInput, Oxygen]` now.
pub fn sub_inputs(world: &mut World, e: Entity) -> Option<[f32; 4]> {
    let mut v = world.get::<Engine>(e)?.0.clone();
    v.flags = flags::get(world, e);
    let on = rsf_vehicle::engine::state(&v) == rsf_vehicle::engine::EngineState::On;
    let up_down = rsf_vehicle::sub::up_down_input(&v, crate::determinism::start::time(world));
    Some([v.sub.rudder, if on { v.sub.throttle } else { 0.0 }, up_down, v.sub.oxygen])
}
