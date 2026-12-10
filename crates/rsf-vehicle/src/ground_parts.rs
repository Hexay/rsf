//! Small `Bike` / `ModularCar` / `MagnetCrane` / `HotAirBalloon` physics answers and flag setters.

use crate::entity::{EntityEnv, set_max_health};
use crate::flags;
use crate::ground::GroundEnv;
use crate::marine::Priority;
use crate::math::{Quat, V3};
use crate::terrain::{Surface, Terrain};

pub trait GroundPartsEnv: GroundEnv + crate::entity::BodyEnv {
    /// `rigidBody.angularVelocity`
    fn angular_velocity(&mut self, ent: u64) -> V3;
    fn set_angular_velocity(&mut self, ent: u64, w: V3);
    /// `(rigidBody.position, rigidBody.rotation)`
    fn body_pose(&mut self, ent: u64) -> (V3, Quat);
    /// `carPhysics.IsGrounded()` (`None`: no `carPhysics`).
    fn car_physics_grounded(&mut self, ent: u64) -> Option<bool>;
    /// `wheel.wheelCollider.transform.localPosition.z` of `GetWheels()[i]`.
    fn wheel_local_z(&mut self, ent: u64, wheel: usize) -> f32;
    /// `driverSeatInputs.Values[i].steerMod`
    fn driver_seat_steer_mods(&mut self, ent: u64) -> Vec<bool>;
    /// Each `HotAirBalloonArmor` child's `AdditionalHealth`, in `children` order.
    fn armor_additional_health(&mut self, ent: u64) -> Vec<f32>;
}

/// port: ModularCar.get_OnSurface()
/// port: Bike.get_OnSurface()
/// port: MagnetCrane.get_OnSurface()
pub fn on_surface(handler: Option<&Terrain>) -> Surface {
    handler.map_or(Surface::Default, |t| t.surface)
}

/// port: Bike.AngleDifference(Single,Single)
pub fn angle_difference(a: f32, b: f32) -> f32 {
    ((a as f64 - b as f64 + 540.0) % 360.0 - 180.0) as f32
}

/// port: Bike.GetSteerMaxMult(Single)
pub fn bike_steer_max_mult(speed: f32, in_burnout_mode: bool) -> f32 {
    if speed < 0.0 {
        0.5
    } else if !in_burnout_mode {
        1.0
    } else {
        1.35
    }
}

/// port: Bike.PDDirectionStab()
pub fn bike_pd_direction_stab(env: &mut dyn GroundPartsEnv, ent: u64) {
    let mut w = env.angular_velocity(ent);
    let grounded = env.car_physics_grounded(ent).unwrap_or(false);
    let steer_angle = if grounded { env.steer_angle(ent) } else { 0.0 };
    bike_clamp_yaw_rate(&mut w, grounded, steer_angle);
    env.set_angular_velocity(ent, w);
}

/// `Bike.PDDirectionStab`'s clamp of `angularVelocity.y`, shared with the PhysX body (rsf-server bike_px.rs).
pub fn bike_clamp_yaw_rate(w: &mut V3, grounded: bool, steer_angle: f32) {
    let num = if grounded { (0.05 + (steer_angle as f64).abs() * 0.15) as f32 } else { 0.05 };
    w[1] = crate::math::clamp(w[1], -num, num);
}

/// port: Bike.get_Mass()
pub fn bike_mass(env: &mut dyn GroundPartsEnv, ent: u64) -> f32 {
    env.body_mass(ent)
}

/// port: Bike.GetWheelsMidPos() — front 0, rear 1.
/// port: ModularCar.GetWheelsMidPos() — FL 0, RL 2.
pub fn wheels_mid_pos(env: &mut dyn GroundPartsEnv, ent: u64, front: usize, rear: usize) -> f32 {
    ((env.wheel_local_z(ent, front) as f64 - env.wheel_local_z(ent, rear) as f64) * 0.5) as f32
}

/// port: Bike.set_IsSprinting(Boolean)
pub fn bike_set_is_sprinting(env: &mut dyn EntityEnv, ent: u64, value: bool) {
    set_flag_if_changed(env, ent, flags::RESERVED9, value);
}

/// port: Bike.set_IsBunnyhopping(Boolean)
pub fn bike_set_is_bunnyhopping(env: &mut dyn EntityEnv, ent: u64, value: bool) {
    set_flag_if_changed(env, ent, flags::RESERVED10, value);
}

fn set_flag_if_changed(env: &mut dyn EntityEnv, ent: u64, flag: i32, value: bool) {
    if (env.flags_of(ent) & flag != 0) != value {
        env.set_flag_scoped(ent, flag, value);
    }
}

/// port: ModularCar.RollOffDriveForce(Single)
pub fn car_roll_off_drive_force(drive_force: f32) -> f32 {
    ((0.9999175f32 as f64).powf(drive_force as f64) as f32 as f64 * drive_force as f64) as f32
}

/// port: ModularCar.GetMaxForwardSpeed() — `max_drive_force` = `GetMaxDriveForce()`.
pub fn car_max_forward_speed(max_drive_force: f32, total_mass: f32) -> f32 {
    let num = (max_drive_force as f64 / total_mass as f64 * 30.0) as f32;
    ((0.9945f32 as f64).powf(num as f64) as f32 as f64 * num as f64) as f32
}

/// port: ModularCar.GetCOMMultiplier()
pub fn car_com_multiplier(env: &mut dyn GroundPartsEnv, ent: u64, on: bool, airborne: V3, grounded: V3) -> V3 {
    if env.car_physics_grounded(ent) == Some(true) && on { grounded } else { airborne }
}

/// port: ModularCar.DetermineIfStationary() — `prev` is `(prevPosition, prevRotation)`; Unity's
/// `==` on both is approximate.
pub fn car_determine_if_stationary(env: &mut dyn GroundPartsEnv, ent: u64, prev: &mut (V3, Quat)) -> bool {
    let (p, r) = env.body_pose(ent);
    let result = crate::math::eq(p, prev.0) && crate::math::quat_eq(r, prev.1);
    *prev = (p, r);
    result
}

/// port: ModularCar.GetSteerSpeedMod(Single) — the speed is unused.
pub fn car_steer_speed_mod(env: &mut dyn GroundPartsEnv, ent: u64) -> bool {
    env.driver_seat_steer_mods(ent).into_iter().any(|m| m)
}

/// port: MagnetCrane.GetMaxDriveForce()
pub fn crane_max_drive_force(engine_kw: i32) -> f32 {
    engine_kw as f32 * 10.0
}

/// port: Kayak.get_SkipBoatForcedUpdate()
pub fn kayak_skip_boat_forced_update(buoyancy_priority: Priority) -> bool {
    buoyancy_priority == Priority::Low
}

/// port: VehicleModuleSeating.get_HasSeating()
pub fn module_has_seating(mount_points: usize) -> bool {
    mount_points > 0
}

/// port: ModularCarCodeLock.get_HasALock()
pub fn code_lock_has_a_lock(code: &str) -> bool {
    !code.is_empty()
}

/// `HotAirBalloon`'s owner entry.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BalloonOwner {
    pub creator: Option<u64>,
    pub safe_area_radius: f32,
    pub safe_area_origin: V3,
}

const LOCKED: i32 = 0x10;

/// port: HotAirBalloon.ClearOwnerEntry()
pub fn balloon_clear_owner_entry(env: &mut dyn EntityEnv, ent: u64, o: &mut BalloonOwner) {
    o.creator = None;
    env.set_flag_scoped(ent, LOCKED, false);
    o.safe_area_radius = -1.0;
    o.safe_area_origin = [0.0; 3];
}

/// port: HotAirBalloon.MaxHealth() — server side (the armor sum is client only).
pub fn balloon_max_health(env: &mut dyn EntityEnv, ent: u64) -> f32 {
    let o = env.max_health_override(ent);
    if o > 0.0 { o } else { env.base_max_health(ent) }
}

/// port: HotAirBalloon.RebuildMaxHealthFromEquipment()
pub fn balloon_rebuild_max_health_from_equipment(env: &mut dyn GroundPartsEnv, ent: u64) {
    if env.max_health_override(ent) > 0.0 {
        return;
    }
    let mut num = env.start_max_health(ent);
    for h in env.armor_additional_health(ent) {
        num += h;
    }
    set_max_health(env, ent, num);
}

/// port: ModularCarRadio.Save(SaveInfo) — `car_radio_save` is `CarRadio.Save(info)`.
pub fn car_radio_save(env: &mut dyn EntityEnv, ent: u64, for_disk: bool, car_radio_save: impl FnOnce(&mut dyn EntityEnv)) {
    env.base_entity_save(ent, for_disk);
    car_radio_save(env);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angle_difference_wraps_to_plus_minus_180() {
        assert_eq!(angle_difference(10.0, 350.0), 20.0);
        assert_eq!(angle_difference(350.0, 10.0), -20.0);
        assert_eq!(bike_steer_max_mult(-1.0, true), 0.5);
        assert_eq!(crane_max_drive_force(150), 1500.0);
    }
}
