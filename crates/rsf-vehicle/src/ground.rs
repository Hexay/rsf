//! `ModularCar` / `Bike` accessors, init and decay, and `Sled`'s decay. `CarPhysics`, hinges and
//! the module entities are the engine's ([`GroundEnv`]).

use crate::Vehicle;
use crate::entity::damage;
use crate::math::V3;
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
