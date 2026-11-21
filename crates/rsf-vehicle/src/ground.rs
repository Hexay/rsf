//! `ModularCar` / `Bike` accessors, init and decay, and `Sled`'s decay. `CarPhysics`, hinges and
//! the module entities are the engine's ([`GroundEnv`]).

use crate::Vehicle;
use crate::entity::damage;
use crate::fuel::get_fuel_amount;
use crate::math::{V3, clamp01};
use crate::ride::throttle_input;
use crate::mountable::MountEnv;

pub trait GroundEnv: MountEnv {
    /// `carPhysics.SteerAngle`
    fn steer_angle(&mut self, ent: u64) -> f32;
    /// `carPhysics.DriveWheelVelocity`
    fn drive_wheel_velocity(&mut self, ent: u64) -> f32;
    /// `sidecarPhysicsHinge.localEulerAngles.z` (`GetLocalRotMT` under parallel saves: the same).
    fn sidecar_hinge_z(&mut self, ent: u64) -> f32;
    /// `AssociatedItemDef.condition.max`
    fn associated_item_condition_max(&mut self, ent: u64) -> f32;
    /// The base class's `ServerInit()`.
    fn base_server_init(&mut self, ent: u64);
    /// `carPhysics = new CarPhysics<ModularCar>(…)`, `serverTerrainHandler = new VehicleTerrainHandler(this)`.
    fn create_car_physics(&mut self, ent: u64);
    /// `ModularCar.SpawnPreassignedModules()`
    fn spawn_preassigned_modules(&mut self, ent: u64);
    /// `Time.realtimeSinceStartup`
    fn realtime(&self) -> f32;
    /// `ModularCar.allCarsList.Add(ent)`
    fn all_cars_add(&mut self, ent: u64);
    /// `mainChassisCollider`'s `(center, size)`.
    fn main_chassis_collider(&mut self, ent: u64) -> (V3, V3);
    /// `InvokeRandomized(method, delay, repeat, random)`
    fn invoke_randomized(&mut self, ent: u64, method: &'static str, delay: f32, repeat: f32, random: f32);
    /// The prefab's body setup in a `ServerInit`: `rigidBody.centerOfMass` from its transform (and
    /// a bike's `inertiaTensor`, sidecar hinge handle), `new VehicleTerrainHandler` (`ray_length`:
    /// a set `RayLength`), and for cars/bikes `new CarPhysics`.
    fn init_body(&mut self, ent: u64, car_physics: bool, ray_length: Option<f32>);
    /// The fuel system's `GetInstanceID()` / `SetInstanceID(id)`.
    fn fuel_instance_id(&mut self, ent: u64) -> u64;
    fn set_fuel_instance_id(&mut self, ent: u64, id: u64);
    /// `GetNetworkTime(in info.cachedTime)`
    fn network_time_cached(&mut self, ent: u64) -> f32;
}

/// `Bike`'s server fields outside [`crate::ride::Ride`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BikeState {
    pub in_burnout_mode: bool,
    pub cached_fuel_fraction: f32,
    pub has_sidecar: bool,
}

/// port: Bike.get_DriveWheelVelocity() — a burnout adds `ThrottleInput × 20`.
pub fn bike_drive_wheel_velocity(env: &mut dyn GroundEnv, v: &Vehicle, b: &BikeState) -> f32 {
    let num = env.drive_wheel_velocity(v.id);
    let t = throttle_input(v);
    if b.in_burnout_mode && t > 0.1 { (num as f64 + t as f64 * 20.0) as f32 } else { num }
}

/// port: Bike.GetFuelFraction()
pub fn bike_fuel_fraction(env: &mut dyn GroundEnv, v: &Vehicle) -> f32 {
    clamp01(get_fuel_amount(env, &v.fuel) as f32 / 100.0)
}

/// port: Bike.ServerInit()
pub fn bike_server_init(env: &mut dyn GroundEnv, v: &mut Vehicle) {
    env.base_server_init(v.id);
    v.ride.last_used = env.time();
    env.init_body(v.id, true, None);
    v.ride.sprint_left = 1.0;
    env.invoke_randomized(v.id, "Bike.UpdateClients", 0.0, 0.1, 0.01);
    let delay = env.random_range(30.0, 60.0);
    env.invoke_randomized(v.id, "Bike.BikeDecay", delay, 60.0, 6.0);
}

/// port: Bike.Load(LoadInfo) — past `base.Load`: `bike` = `(fuelStorageID, fuelFraction)`.
pub fn bike_load(env: &mut dyn GroundEnv, ent: u64, b: &mut BikeState, bike: Option<(u64, f32)>) {
    if let Some((fuel_id, fraction)) = bike {
        env.set_fuel_instance_id(ent, fuel_id);
        b.cached_fuel_fraction = fraction;
    }
}

/// `ProtoBuf.Bike` as `Bike.Save` fills it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BikeSave {
    pub steer_input: f32,
    pub drive_wheel_vel: f32,
    pub throttle_input: f32,
    pub brake_input: f32,
    pub fuel_storage_id: u64,
    pub fuel_fraction: f32,
    /// `(sidecarAngle, time)` with a sidecar.
    pub sidecar: Option<(f32, f32)>,
}

/// port: Bike.Save(SaveInfo) — past `base.Save`.
pub fn bike_save(env: &mut dyn GroundEnv, v: &Vehicle, b: &BikeState) -> BikeSave {
    let mut s = BikeSave {
        steer_input: steer_angle(env, v.id),
        drive_wheel_vel: bike_drive_wheel_velocity(env, v, b),
        throttle_input: throttle_input(v),
        brake_input: v.ride.brake,
        fuel_storage_id: env.fuel_instance_id(v.id),
        fuel_fraction: bike_fuel_fraction(env, v),
        sidecar: None,
    };
    if b.has_sidecar {
        s.sidecar = Some((sidecar_angle(env, v.id), env.network_time_cached(v.id)));
    }
    s
}

/// port: GroundVehicle.OnFlagsChanged(Flags,Flags) — past `base.OnFlagsChanged`: the virtual
/// `ServerFlagsChanged` on a change.
pub fn ground_on_flags_changed(old: i32, next: i32, server_flags_changed: impl FnOnce(i32, i32)) {
    if old != next {
        server_flags_changed(old, next);
    }
}

/// port: Sled.ServerInit() — `RayLength` 0.6, the `DecayOverTime` invoke.
pub fn sled_server_init(env: &mut dyn GroundEnv, ent: u64) {
    env.base_server_init(ent);
    env.init_body(ent, false, Some(0.6));
    let delay = env.random_range(30.0, 60.0);
    env.invoke_randomized(ent, "Sled.DecayOverTime", delay, 60.0, 6.0);
}

/// port: ModularCar.get_SteerAngle()
/// port: Bike.get_SteerAngle()
pub fn steer_angle(env: &mut dyn GroundEnv, ent: u64) -> f32 {
    env.steer_angle(ent)
}

/// port: ModularCar.get_DriveWheelVelocity()
pub fn drive_wheel_velocity(env: &mut dyn GroundEnv, ent: u64) -> f32 {
    env.drive_wheel_velocity(ent)
}

/// port: Bike.get_SidecarAngle()
pub fn sidecar_angle(env: &mut dyn GroundEnv, ent: u64) -> f32 {
    env.sidecar_hinge_z(ent)
}

/// port: ModularCar.StartHealth()
pub fn car_start_health(env: &mut dyn GroundEnv, ent: u64) -> f32 {
    env.associated_item_condition_max(ent)
}

/// port: ModularCar.DoDecayDamage(Single) — each live module, else the bare chassis.
pub fn car_do_decay_damage(env: &mut dyn GroundEnv, v: &Vehicle, damage: f32) {
    for m in &v.car.modules {
        if !env.is_destroyed(m.id) {
            env.hurt(m.id, damage, damage::DECAY, None, true);
        }
    }
    if v.car.modules.is_empty() {
        env.hurt(v.id, damage, damage::DECAY, None, true);
    }
}

/// `collisionCheckBounds` as `(center, size)`.
pub type Bounds = (V3, V3);

/// port: ModularCar.ServerInit() — `collisionCheckBounds`, `lastEngineOnTime`, the
/// `UpdateClients` and `DecayTick` invokes.
pub fn car_server_init(env: &mut dyn GroundEnv, v: &mut Vehicle) -> Bounds {
    env.base_server_init(v.id);
    env.create_car_physics(v.id);
    if !env.is_loading_save() {
        env.spawn_preassigned_modules(v.id);
    }
    v.car.last_engine_on_time = env.realtime();
    env.all_cars_add(v.id);
    let (center, size) = env.main_chassis_collider(v.id);
    let bounds = (center, [size[0] - 0.5, 0.05, size[2] - 0.5]);
    env.invoke_randomized(v.id, "ModularCar.UpdateClients", 0.0, 0.15, 0.02);
    let delay = env.random_range(30.0, 60.0);
    env.invoke_randomized(v.id, "ModularCar.DecayTick", delay, 60.0, 6.0);
    bounds
}

/// `Sled.DecayAmount` (prefab default).
pub const SLED_DECAY_AMOUNT: f32 = 10.0;

/// port: Sled.DecayOverTime() — `Hurt(float)`: `Hurt(Abs(amount), Generic)`.
pub fn sled_decay_over_time(env: &mut dyn GroundEnv, ent: u64, decay_amount: f32) {
    if !env.any_mounted(ent) {
        env.hurt(ent, decay_amount.abs(), 0, None, true);
    }
}
