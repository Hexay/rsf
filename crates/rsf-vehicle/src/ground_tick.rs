//! `GroundVehicle.VehicleFixedUpdate` / `GetModifiedDrag` and `Sled`'s tick and trigger kill.

use crate::Vehicle;
use crate::flags;
use crate::ground::GroundEnv;
use crate::math::{V3, inverse_lerp};
use crate::mountable::{GroundCollision, is_moving_or_on};
use crate::terrain;

const RESERVED5: i32 = 0x800;

pub trait GroundTickEnv: GroundEnv + crate::entity::BodyEnv {
    /// `GetLocalVelocity()`
    fn local_velocity(&mut self, ent: u64) -> V3;
    /// `GroundVehicle.DoCollisionDamage(hitEntity, damage)` (rsf-server).
    fn do_collision_damage(&mut self, ent: u64, hit: u64, damage: f32);
    /// `trigger.entityContents`
    fn trigger_entity_contents(&mut self, trigger: u64) -> Vec<u64>;
    /// `entity is BaseVehicleModule m && m.Vehicle != null`: its vehicle.
    fn module_parent_vehicle(&mut self, ent: u64) -> Option<u64>;
    /// `IsStationary()`
    fn is_stationary(&mut self, ent: u64) -> bool;
    /// `Kill(DestroyMode.Gib)`
    fn kill_gib_entity(&mut self, ent: u64);
    /// `Quaternion.FromToRotation(from, to)` (native).
    fn quat_from_to_rotation(&mut self, from: V3, to: V3) -> crate::math::Quat;
}

/// port: GroundVehicle.VehicleFixedUpdate() — `base` is `BaseVehicle.VehicleFixedUpdate`;
/// `velocity` is `Velocity`.
pub fn ground_vehicle_fixed_update(env: &mut dyn GroundTickEnv, v: &mut Vehicle, g: &mut GroundCollision, next_collision_damage_time: &mut f32, velocity: &mut V3, base: impl FnOnce(&mut dyn GroundTickEnv, &mut Vehicle)) {
    base(env, v);
    *velocity = if is_moving_or_on(env, v) { env.local_velocity(v.id) } else { [0.0; 3] };
    if v.flags & RESERVED5 != 0 && !env.any_mounted(v.id) {
        let old = v.flags;
        env.flags_scope(v, old, 0, RESERVED5);
    }
    let now = env.time();
    if now < *next_collision_damage_time {
        return;
    }
    *next_collision_damage_time = now + 0.33;
    for (hit, damage) in std::mem::take(&mut g.damage_since_last_tick) {
        env.do_collision_damage(v.id, hit, damage);
    }
}

/// port: GroundVehicle.GetModifiedDrag()
pub fn ground_modified_drag(now: f32, g: &GroundCollision, drag_mod_duration: f32, drag_mod: f32) -> f32 {
    let since = now - g.drag_mod_set;
    ((1.0 - inverse_lerp(0.0, drag_mod_duration, since) as f64) * drag_mod as f64) as f32
}

/// port: Bike.GetModifiedDrag() — `base` is [`ground_modified_drag`]'s answer.
pub fn bike_modified_drag(env: &mut dyn GroundTickEnv, v: &Vehicle, base: f32) -> f32 {
    if v.flags & flags::ON != 0 || env.has_driver(v.id) {
        return base;
    }
    if base > 0.5 { base } else { 0.5 }
}

/// port: Sled.OnObjects(TriggerNotify)
pub fn sled_on_objects(env: &mut dyn GroundTickEnv, sled: u64, trigger: u64) {
    for e in env.trigger_entity_contents(trigger) {
        if env.is_a(e, "Sled") {
            continue;
        }
        if let Some(car) = env.module_parent_vehicle(e)
            && (env.flags_of(car) & flags::ON != 0 || !env.is_stationary(car))
        {
            env.kill_gib_entity(sled);
            break;
        }
        if env.is_a(e, "BaseVehicle") && env.has_driver(e) && (env.is_moving(e) || env.flags_of(e) & flags::ON != 0) {
            env.kill_gib_entity(sled);
            break;
        }
    }
}

/// port: Sled.VehicleFixedUpdate() — `base` is `BaseVehicle.VehicleFixedUpdate`.
pub fn sled_fixed_update(env: &mut dyn GroundTickEnv, v: &mut Vehicle, threshold: f32, force: f32, base: impl FnOnce(&mut dyn GroundTickEnv, &mut Vehicle)) {
    base(env, v);
    if !env.any_mounted(v.id) {
        return;
    }
    terrain::fixed_update(env, v);
    if v.terrain.grounded {
        return;
    }
    let up = env.up(v.id);
    let rot = env.body_rotation(v.id);
    let ftr = env.quat_from_to_rotation(up, [0.0, 1.0, 0.0]);
    let b = crate::math::mul(ftr, rot);
    if crate::math::quat_angle(rot, b) > threshold {
        let t = (env.fixed_dt() as f64 * force as f64) as f32;
        let r = env.slerp(rot, b, t);
        env.move_rotation(v.id, r);
    }
}
