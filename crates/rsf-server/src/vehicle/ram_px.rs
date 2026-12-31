//! `BatteringRam.VehicleFixedUpdate` on a ram the PhysX scene simulates (item_physics/physx/cars, its door: car_door).

use bevy_ecs::prelude::*;
use rsf_vehicle::Vehicle;
use rsf_vehicle::engine::{EngineState, state};

use super::car_px::{Inputs, RamForce};
use super::engine::env::WorldEnv;
use crate::item_physics::physx::car_door;
use crate::truth::car_fields::RamIcar;

/// port: BatteringRam.VehicleFixedUpdate — BaseSiegeWeapon's steps CarPhysics too, so it runs twice a step.
#[crate::probe::hit]
pub fn fixed_update(env: &mut WorldEnv, v: &mut Vehicle) {
    rsf_vehicle::base::stationary_scope(env, v, false);
    super::car_px::fixed_update(env, v);
    rsf_vehicle::terrain::fixed_update(env, v);
    super::car_px::fixed_update(env, v);
    rsf_vehicle::ram::engine_check(env, v);
    // TODO(exact): a broken door joint's gib (`Reserved15`, SpawnDoorGib)
    car_door::follow_state(env.world, env.e);
    rsf_vehicle::ram::burn_fuel(env, v);
}

/// BatteringRam's ICar: `GetMaxDriveForce` = engineKW · 10, `steerMod` is never set.
pub(super) fn inputs(env: &mut WorldEnv, v: &Vehicle, ram: RamIcar) -> Inputs {
    let (b, force) = (&v.car.body, ram.engine_kw as f32 * 10.0);
    Inputs {
        has_driver: rsf_vehicle::env::has_driver(env, v.id),
        is_on: state(v) == EngineState::On,
        throttle: rsf_vehicle::ram::throttle_input(v),
        brake: v.ride.brake,
        steer: v.ride.steer.clamp(-1.0, 1.0),
        max_drive_force: force,
        max_forward_speed: ram.max_forward_speed,
        surface: rsf_vehicle::ground_parts::on_surface(Some(&v.terrain)),
        since_last_push: super::push::since_last_push(env.world, env.e),
        mass: b.mass,
        center_of_mass: [b.cmass.p.x, b.cmass.p.y, b.cmass.p.z],
        ram: Some(RamForce { max: force, health_fraction: crate::combat::health_port::health_fraction(env.world, env.e) }),
        ..Inputs::default()
    }
}

/// `DriveWheelVelocity` and `DoorAngle` of a ram a step has moved.
pub fn wheel_and_door(world: &World, e: Entity) -> Option<(f32, f32)> {
    let door = car_door::angles(world, e)?.x;
    let physics = world.get::<super::engine::Engine>(e)?.0.car.physics.as_ref()?;
    Some((physics.drive_wheel_velocity, door))
}
