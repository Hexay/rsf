//! `carPhysics.FixedUpdate` on a modular car the PhysX scene simulates (item_physics/physx/cars): the driver
//! inputs and engine answers from the car's model, the Rigidbody and WheelColliders from the actor (`car_px_env`).

use bevy_ecs::prelude::*;
use rsf_vehicle::Vehicle;
use rsf_vehicle::car_physics::CarWheel;
use rsf_vehicle::engine::{EngineState, state};

use super::car_px_env::CarEnv;
use super::engine::env::WorldEnv;
use crate::item_physics::physx::cars;
use crate::truth::car_fields::CarFields;

/// The car's `carSettings` and wheels (truth entities.json).
pub fn fields(world: &World, e: Entity) -> Option<CarFields> {
    super::prefab(world, e)?.fields.vehicle.as_ref()?.car.clone()
}

/// What CarPhysics asks the car (`ICar`), answered up front from its model.
#[derive(Debug, Clone, Default)]
pub struct Inputs {
    pub has_driver: bool,
    pub is_on: bool,
    pub throttle: f32,
    pub brake: f32,
    pub steer: f32,
    pub handbrake: bool,
    pub max_drive_force: f32,
    pub max_forward_speed: f32,
    /// Each engine module with its `GetMaxDriveForce()`.
    pub engines: Vec<(rsf_vehicle::module_engine::EngineModule, f32)>,
    pub steer_speed_mod: bool,
    pub surface: rsf_vehicle::terrain::Surface,
    pub since_last_push: f32,
    pub mass: f32,
    pub center_of_mass: [f32; 3],
}

fn inputs(env: &mut WorldEnv, v: &Vehicle) -> Inputs {
    let max_drive_force = rsf_vehicle::car::get_max_drive_force(env, v);
    let engines = v.car.modules.iter().filter_map(|m| m.engine).map(|m| (m, rsf_vehicle::module_engine::get_max_drive_force(env, &m))).collect();
    let b = &v.car.body;
    Inputs {
        has_driver: rsf_vehicle::env::has_driver(env, v.id),
        is_on: state(v) == EngineState::On,
        throttle: rsf_vehicle::car::get_throttle_input(env, v),
        brake: rsf_vehicle::car::get_brake_input(env, v),
        steer: rsf_vehicle::car::get_steer_input(env, v),
        handbrake: rsf_vehicle::car::get_handbrake_input(env, v),
        max_drive_force,
        max_forward_speed: rsf_vehicle::ground_parts::car_max_forward_speed(max_drive_force, v.car.total_mass),
        engines,
        steer_speed_mod: v.car.seats.iter().any(|(_, s)| s.steer_mod),
        surface: rsf_vehicle::ground_parts::on_surface(Some(&v.terrain)),
        since_last_push: super::push::since_last_push(env.world, env.e),
        mass: b.mass,
        center_of_mass: [b.cmass.p.x, b.cmass.p.y, b.cmass.p.z],
    }
}

/// ModularCar.VehicleFixedUpdate's `carPhysics.FixedUpdate(dt, GetSpeed())`, the `CarPhysics` made at the car's
/// first simulated step.
pub fn fixed_update(env: &mut WorldEnv, v: &mut Vehicle) {
    let e = env.e;
    let Some(f) = fields(env.world, e) else { return };
    let Some(mid) = cars::with_car(env.world, e, |_, c| mid_wheel_pos(c)) else { return };
    let speed = rsf_vehicle::env::get_speed(env, "GroundVehicle.GetSpeed", v.id);
    let dt = crate::item_physics::FIXED_DT;
    let inputs = inputs(env, v);
    let wheels: Vec<CarWheel> = f.wheels.iter().map(|(w, _)| *w).collect();
    // CarPhysics' ctor stamps lastMovingTime with realtime; the sleep check reads Time.time
    let now = crate::sim::realtime(env.world);
    let mut cenv = CarEnv::new(env.world, e, inputs);
    let mut st = match v.car.physics.take() {
        Some(st) => st,
        None => rsf_vehicle::car_physics_update::new(&mut cenv, wheels.len(), mid, now),
    };
    rsf_vehicle::car_physics_update::fixed_update(&mut cenv, &mut st, &f.settings, &wheels, dt, speed);
    v.car.physics = Some(st);
}

/// `GetWheelsMidPos()`: FL and RL WheelColliders' `localPosition.z`.
fn mid_wheel_pos(c: &cars::CarPx) -> f32 {
    let z = |i: usize| c.rigs.get(i).and_then(|r| r.levels.last()).map_or(0.0, |l| l.position.z);
    ((f64::from(z(0)) - f64::from(z(2))) * 0.5) as f32
}

/// A replay's pinned pose for a car PhysX simulates: not applied but logged against ours and against the car left
/// where it joined (`physx-car` lines: research/vehicles/wheelcollider.md § Wiring). True when it took the pose.
pub fn reference(world: &World, e: Entity, t: f64, pos: [f32; 3], rot: [f32; 3]) -> bool {
    let Some((start, start_rot)) = cars::start(world, e) else { return false };
    let Some(tf) = world.get::<crate::entity::Transform>(e) else { return false };
    let vanilla = rsf_physics::v3(pos[0], pos[1], pos[2]);
    let euler_gap = |r: [f32; 3]| (0..3).map(|i| ((r[i] - rot[i]).rem_euclid(360.0) + 180.0).rem_euclid(360.0) - 180.0).fold(0.0f32, |m, d| m.max(d.abs()));
    let uid = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0);
    let (ours, ours_rot) = (rsf_physics::Vec3::from(tf.position), [tf.rotation.x, tf.rotation.y, tf.rotation.z]);
    tracing::info!(
        "physx-car uid {uid} t {t:.3} ours {:.4} static {:.4} rot ours {:.3} static {:.3}",
        (ours - vanilla).length(),
        (start - vanilla).length(),
        euler_gap(ours_rot),
        euler_gap(start_rot)
    );
    true
}

/// The simulated car's Rigidbody velocity (`GroundVehicle.GetSpeed`'s `Velocity`), `None` off the scene.
pub fn velocity(world: &World, e: Entity) -> Option<rsf_physics::Vec3> {
    let v = cars::state(world, e)?.v;
    Some(rsf_physics::v3(v[0], v[1], v[2]))
}
