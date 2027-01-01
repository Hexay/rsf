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
    /// `GroundVehicle.GetModifiedDrag`
    pub temp_drag: f32,
    /// A bike's own ICar answers (`Bike`, not `IHandbrakeCar`).
    pub bike: Option<BikeIcar>,
    /// `MagnetCrane.GetMaxDriveForce` for its own `GetAdjustedDriveForce` (no `IHandbrakeCar` either).
    pub crane: Option<f32>,
    /// A ram's for `BaseSiegeWeapon.GetAdjustedDriveForce` (no `IHandbrakeCar` either).
    pub ram: Option<RamForce>,
    /// A snowmobile's (no `IHandbrakeCar` either).
    pub snow: Option<super::snowmobile_px::SnowIcar>,
}

#[derive(Debug, Clone, Copy)]
pub struct RamForce {
    pub max: f32,
    pub health_fraction: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct BikeIcar {
    pub tune: rsf_vehicle::bike_port::BikeTune,
    pub health_fraction: f32,
    pub flags: i32,
    pub burnout: bool,
}

fn inputs(env: &mut WorldEnv, v: &Vehicle, bike: Option<rsf_vehicle::bike_port::BikeTune>) -> Inputs {
    if let Some(tune) = bike {
        return bike_inputs(env, v, tune);
    }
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
        ..Inputs::default()
    }
}

/// MagnetCrane's ICar: `GetThrottleInput`, `GetBrakeInput`, `GetSteerInput`, `GetMaxDriveForce` = engineKW · 10,
/// `GetMaxForwardSpeed` = 13, `GetSteerSpeedMod` false.
fn crane_inputs(env: &mut WorldEnv, v: &Vehicle, engine_kw: i32) -> Inputs {
    let (c, b, force) = (&v.crane, &v.car.body, engine_kw as f32 * 10.0);
    Inputs {
        has_driver: rsf_vehicle::env::has_driver(env, v.id),
        is_on: state(v) == EngineState::On,
        throttle: c.throttle_input,
        // ours ports no PlayerServerInput: `handbrakeOn` stays its initial true (rsf_vehicle::crane::get_brake_input)
        brake: 1.0,
        steer: c.steer_input,
        max_drive_force: force,
        max_forward_speed: 13.0,
        surface: rsf_vehicle::ground_parts::on_surface(Some(&v.terrain)),
        since_last_push: super::push::since_last_push(env.world, env.e),
        mass: b.mass,
        center_of_mass: [b.cmass.p.x, b.cmass.p.y, b.cmass.p.z],
        crane: Some(force),
        ..Inputs::default()
    }
}

/// Bike's ICar: `ThrottleInput` (0 while off), `BrakeInput`, `GetSteerInput`, GetMaxDriveForce/GetMaxForwardSpeed
/// on `Mass`, `GetSteerSpeedMod` = `inBurnoutMode`.
fn bike_inputs(env: &mut WorldEnv, v: &Vehicle, tune: rsf_vehicle::bike_port::BikeTune) -> Inputs {
    use rsf_vehicle::bike_port as bp;
    let health_fraction = crate::combat::health_port::health_fraction(env.world, env.e);
    let b = &v.car.body;
    Inputs {
        has_driver: rsf_vehicle::env::has_driver(env, v.id),
        is_on: state(v) == EngineState::On,
        throttle: rsf_vehicle::ride::throttle_input(v),
        brake: v.ride.brake,
        steer: bp::get_steer_input(v.ride.steer),
        handbrake: false,
        max_drive_force: bp::max_drive_force(&tune, health_fraction, v.flags),
        max_forward_speed: bp::max_forward_speed(&tune, health_fraction, v.flags, b.mass),
        engines: Vec::new(),
        steer_speed_mod: v.ride.burnout,
        surface: rsf_vehicle::ground_parts::on_surface(Some(&v.terrain)),
        since_last_push: super::push::since_last_push(env.world, env.e),
        mass: b.mass,
        center_of_mass: [b.cmass.p.x, b.cmass.p.y, b.cmass.p.z],
        bike: Some(BikeIcar { tune, health_fraction, flags: v.flags, burnout: v.ride.burnout }),
        ..Inputs::default()
    }
}

/// ModularCar.VehicleFixedUpdate's `carPhysics.FixedUpdate(dt, GetSpeed())`, the `CarPhysics` made at the car's
/// first simulated step; that speed, none for a car the scene doesn't hold.
pub fn fixed_update(env: &mut WorldEnv, v: &mut Vehicle) -> Option<f32> {
    let e = env.e;
    let f = fields(env.world, e)?;
    // Bike's wheelRear, BatteringRam's `wheels[5]`, Snowmobile's wheelTreadRL, a car's wheelRL
    let rear = if f.bike.is_some() { 1 } else if f.ram.is_some() { 5 } else if f.snow.is_some() { 4 } else { 2 };
    // MagnetCrane.GetWheelsMidPos is 0
    let mid = cars::with_car(env.world, e, |_, c| if f.crane_kw.is_some() { 0.0 } else { mid_wheel_pos(c, rear) })?;
    let speed = rsf_vehicle::env::get_speed(env, "GroundVehicle.GetSpeed", v.id);
    let dt = crate::item_physics::FIXED_DT;
    let temp_drag = rsf_vehicle::ground_tick::ground_modified_drag(crate::determinism::start::time(env.world), &v.ground, v.ground.drag_mod_duration, v.ground.drag_mod);
    let inputs = match (f.crane_kw, f.ram) {
        (Some(kw), _) => crane_inputs(env, v, kw),
        (None, Some(ram)) => super::ram_px::inputs(env, v, ram),
        (None, None) if v.kind.is_siege() => super::engine::siege::inputs(env, v),
        (None, None) => match &f.snow {
            Some(tune) => super::snowmobile_px::inputs(env, v, tune),
            None => inputs(env, v, f.bike),
        },
    };
    let disable_handbrakes = f.settings.disable_handbrakes || super::engine::siege::handbrakes_disabled(v);
    let can_sleep = f.settings.can_sleep && !super::engine::siege::towed(v);
    let settings = rsf_vehicle::car_physics::Settings { disable_handbrakes, can_sleep, ..f.settings };
    let wheels: Vec<CarWheel> = f.wheels.iter().map(|(w, _)| *w).collect();
    // CarPhysics' ctor stamps lastMovingTime with realtime; the sleep check reads Time.time
    let now = crate::sim::realtime(env.world);
    let mut cenv = CarEnv::new(env.world, e, Inputs { temp_drag, ..inputs });
    let mut st = match v.car.physics.take() {
        Some(st) => st,
        None => rsf_vehicle::car_physics_update::new(&mut cenv, wheels.len(), mid, now),
    };
    rsf_vehicle::car_physics_update::fixed_update(&mut cenv, &mut st, &settings, &wheels, dt, speed);
    crate::item_physics::physx::car_trace::tyres(v.id, speed, &st);
    v.car.physics = Some(st);
    if let Some(snow) = cenv.into_snow() {
        super::snowmobile_px::store_drag(env, v, snow);
    }
    Some(speed)
}

/// `GetWheelsMidPos()`: the front (FL) and `rear` (a car's RL, a bike's wheelRear) WheelColliders' `localPosition.z`.
fn mid_wheel_pos(c: &cars::CarPx, rear: usize) -> f32 {
    let z = |i: usize| c.rigs.get(i).and_then(|r| r.levels.last()).map_or(0.0, |l| l.position.z);
    ((f64::from(z(0)) - f64::from(z(rear))) * 0.5) as f32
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
        "physx-car uid {uid} t {t:.3} ours {:.4} static {:.4} rot ours {:.3} static {:.3} exact {}",
        (ours - vanilla).length(),
        (start - vanilla).length(),
        euler_gap(ours_rot),
        euler_gap(start_rot),
        ours == vanilla && ours_rot == rot
    );
    true
}

/// The simulated car's Rigidbody velocity (`GroundVehicle.GetSpeed`'s `Velocity`), `None` off the scene.
pub fn velocity(world: &World, e: Entity) -> Option<rsf_physics::Vec3> {
    let v = cars::state(world, e)?.v;
    Some(rsf_physics::v3(v[0], v[1], v[2]))
}
