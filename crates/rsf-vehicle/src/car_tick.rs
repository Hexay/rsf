//! `ModularCar.VehicleFixedUpdate`: wheel physics, engine state, hurt triggers, the bad-pose rollback
//! and the centre-of-mass refresh.

use crate::Vehicle;
use crate::engine::check_engine_state;
use crate::ground_tick::GroundTickEnv;
use crate::math::{Quat, V3};
use crate::terrain;

pub trait CarTickEnv: GroundTickEnv {
    /// `GetSpeed()`
    fn car_speed(&mut self, ent: u64) -> f32;
    /// `carPhysics.FixedUpdate(dt, speed)`
    fn car_physics_fixed_update(&mut self, ent: u64, dt: f32, speed: f32);
    /// `hurtTriggerFront` / `hurtTriggerRear` `.gameObject.SetActive(active)`
    fn set_hurt_trigger_active(&mut self, ent: u64, front: bool, active: bool);
    /// `GamePhysics.CheckOBB(new OBB(mainChassisCollider.transform, collisionCheckBounds), 1084293377, Ignore)`
    fn chassis_obb_blocked(&mut self, ent: u64) -> bool;
    /// `(rigidBody.position, rigidBody.rotation)`
    fn car_body_pose(&mut self, ent: u64) -> (V3, Quat);
    /// Body and transform to `pose`, both velocities zeroed.
    fn reset_car_pose(&mut self, ent: u64, pose: (V3, Quat));
    /// `GetCOMMultiplier()` (virtual).
    fn car_com_multiplier(&mut self, ent: u64) -> V3;
    /// `rigidBody.centerOfMass = com`
    fn set_car_center_of_mass(&mut self, ent: u64, com: V3);
}

/// `ModularCar`'s per-tick memory.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CarTick {
    pub last_pos_was_bad: bool,
    pub last_good: (V3, Quat),
    pub prev_com_multiplier: V3,
    pub real_local_com: V3,
    pub hurt_trigger_min_speed: f32,
}

/// port: ModularCar.VehicleFixedUpdate() — `base` is BaseModularVehicle's.
pub fn car_fixed_update(env: &mut dyn CarTickEnv, v: &mut Vehicle, t: &mut CarTick, base: impl FnOnce(&mut dyn CarTickEnv, &mut Vehicle)) {
    base(env, v);
    let ent = v.id;
    let speed = env.car_speed(ent);
    let dt = env.fixed_dt();
    env.car_physics_fixed_update(ent, dt, speed);
    check_engine_state(env, v);
    env.set_hurt_trigger_active(ent, true, speed > t.hurt_trigger_min_speed);
    env.set_hurt_trigger_active(ent, false, speed < -t.hurt_trigger_min_speed);
    terrain::fixed_update(env, v);
    if (t.last_pos_was_bad || speed.abs() > 15.0) && env.chassis_obb_blocked(ent) {
        env.reset_car_pose(ent, t.last_good);
        t.last_pos_was_bad = true;
    } else {
        t.last_good = env.car_body_pose(ent);
        t.last_pos_was_bad = false;
    }
    if env.is_moving(ent) {
        let m = env.car_com_multiplier(ent);
        if !crate::math::eq(m, t.prev_com_multiplier) {
            let c = t.real_local_com;
            env.set_car_center_of_mass(ent, [c[0] * m[0], c[1] * m[1], c[2] * m[2]]);
            t.prev_com_multiplier = m;
        }
    }
}
