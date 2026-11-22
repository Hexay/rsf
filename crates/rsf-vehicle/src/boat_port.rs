//! `MotorRowboat` / `BaseBoat` drag and correction forces (their .cs files; `WaterInflatable`:
//! inflatable_port, `CargoShip`: cargo_ship_port). Breadth pass: unwired. Float expressions
//! evaluate in double and round at the store (Mono).

use rsf_unity::arr::{arr, cross, dot, normalized, quat4, sqr_magnitude, sub, vec3};
use rsf_unity::unity::{euler, euler_angles, look_rotation, matrix};
use rsf_physics::{Vec3, v3};

use crate::crane::NegativeGain;
use crate::math::{Quat, V3, inverse_lerp};
use crate::pid::PidQuat;

pub(crate) const ON: i32 = 0x2;

/// port: MotorRowboat.TimeSinceDriver
pub fn time_since_driver(now: f32, last_had_driver_time: f32) -> f32 {
    now - last_had_driver_time
}

/// `MotorRowboat`'s drag tuning (prefab defaults).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowboatDrag {
    pub angular_drag_base: f32,
    pub engine_off_angular_drag_multiplier: f32,
    pub angular_drag_velocity: f32,
    pub land_drag: f32,
    pub water_drag: f32,
    pub engine_off_water_drag_multiplier: f32,
    pub off_axis_drag: f32,
}

impl Default for RowboatDrag {
    fn default() -> Self {
        Self {
            angular_drag_base: 0.5,
            engine_off_angular_drag_multiplier: 1.0,
            angular_drag_velocity: 0.5,
            land_drag: 0.2,
            water_drag: 0.8,
            engine_off_water_drag_multiplier: 1.0,
            off_axis_drag: 1.0,
        }
    }
}

/// `(angularDamping, linearDamping)` `UpdateDrag` sets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Damping {
    pub angular: f32,
    pub linear: f32,
}

/// port: MotorRowboat.UpdateDrag — `velocity` is `rigidBody.linearVelocity`.
pub fn update_drag(d: &RowboatDrag, is_on: bool, velocity: V3, forward: V3, submerged_fraction: f32) -> Damping {
    let value = (velocity[0] as f64 * velocity[0] as f64 + velocity[2] as f64 * velocity[2] as f64) as f32;
    let num = inverse_lerp(0.0, 2.0, value);
    let num2 = (d.angular_drag_base as f64 * if is_on { 1.0 } else { d.engine_off_angular_drag_multiplier as f64 }) as f32;
    let angular = (num2 as f64 + d.angular_drag_velocity as f64 * num as f64) as f32;
    let num3 = if is_on { d.water_drag } else { (d.water_drag as f64 * d.engine_off_water_drag_multiplier as f64) as f32 };
    let mut linear = (d.land_drag as f64 + num3 as f64 * inverse_lerp(0.0, 1.0, submerged_fraction) as f64) as f32;
    if d.off_axis_drag > 0.0 {
        let value2 = dot(forward, normalized(velocity));
        let num4 = inverse_lerp(0.98, 0.92, value2);
        linear = (linear as f64 + num4 as f64 * d.off_axis_drag as f64 * submerged_fraction as f64) as f32;
    }
    Damping { angular, linear }
}

/// port: MotorRowboat.DetermineIfStationary — `local_velocity` is `GetLocalVelocity()`.
pub fn rowboat_determine_if_stationary(local_velocity: V3, any_mounted: bool) -> bool {
    if sqr_magnitude(local_velocity) < 0.5 { !any_mounted } else { false }
}

/// What `MotorRowboat.OnChildAdded` does after `base.OnChildAdded(child)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RowboatChildAdded {
    /// `fuelSystem.CheckNewChild(child)`
    pub check_fuel_child: bool,
    /// `storageUnitInstance.Set((StorageContainer)child)`
    pub set_storage_unit: bool,
}

/// port: MotorRowboat.OnChildAdded — `storage_prefab_id`: `storageUnitPrefab` when valid.
pub fn rowboat_on_child_added(is_spawned: bool, storage_prefab_id: Option<u32>, child_prefab_id: u32) -> RowboatChildAdded {
    RowboatChildAdded { check_fuel_child: is_spawned, set_storage_unit: storage_prefab_id == Some(child_prefab_id) }
}

/// port: MotorRowboat.InitShared — `base.InitShared()`, then a fresh `EntityFuelSystem`
/// (`fuelStoragePrefab`, found among `children`): `new_fuel_system`.
pub fn rowboat_init_shared(base_init_shared: &mut dyn FnMut(), new_fuel_system: &mut dyn FnMut()) {
    base_init_shared();
    new_fuel_system();
}

/// port: BaseBoat.get_SkipBoatForcedUpdate — the base answers false.
pub fn skip_boat_forced_update() -> bool {
    false
}

/// port: BaseBoat.EngineOnEligible
pub fn engine_on_eligible(engine_on: bool, is_flipped: bool, health_fraction: f32) -> bool {
    if engine_on && !is_flipped { health_fraction > 0.0 } else { false }
}

/// `BaseBoat.CorrectionForceMode` (a `ForceMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorrectionForceMode {
    Force,
    Acceleration,
}

/// `BaseBoat`'s correction inspector values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Correction {
    pub apply_correction_forces: bool,
    pub in_air_pid: V3,
    pub in_air_desired_pitch: f32,
    pub wave_pid: V3,
    /// `correctionRange` (x min, y max).
    pub range: [f32; 2],
    pub force_mode: CorrectionForceMode,
    pub spring_force: f32,
    pub spring_damping: f32,
}

pub trait BoatCorrectionEnv {
    fn pose(&mut self, ent: u64) -> (V3, Quat);
    /// `planeFitPoints[i].localPosition` (`None`: not exactly three).
    fn plane_fit_points(&mut self, ent: u64) -> Option<[V3; 3]>;
    /// `WaterLevel.GetWaterLevel(pos, waves: true)`
    fn water_level(&mut self, pos: V3) -> f32;
    fn linear_velocity(&mut self, ent: u64) -> V3;
    fn angular_velocity(&mut self, ent: u64) -> V3;
    /// `rigidBody.AddForce(0, y, 0, mode)`
    fn add_force_y(&mut self, ent: u64, y: f32, mode: CorrectionForceMode);
    /// `rigidBody.AddTorque(t, ForceMode.Acceleration)`
    fn add_torque_acceleration(&mut self, ent: u64, t: V3);
}

fn set_gains(pid: &mut PidQuat, k: V3) -> Result<(), NegativeGain> {
    pid.set_kp(k[0])?;
    pid.set_ki(k[1])?;
    pid.set_kd(k[2])
}

/// port: BaseBoat.ApplyCorrectionForces — `world_anchors` is `worldAnchors`; a negative PID gain
/// is vanilla's setter exception.
#[allow(clippy::too_many_arguments)]
pub fn apply_correction_forces(
    env: &mut dyn BoatCorrectionEnv,
    ent: u64,
    c: &Correction,
    pid: &mut PidQuat,
    world_anchors: &mut [V3; 3],
    engine_on: bool,
    submerged_fraction: f32,
    fixed_dt: f32,
) -> Result<(), NegativeGain> {
    if !c.apply_correction_forces || !engine_on || submerged_fraction < 0.5 {
        return Ok(());
    }
    let Some(points) = env.plane_fit_points(ent) else { return Ok(()) };
    let (position, rotation) = env.pose(ent);
    let euler_y = euler_angles(quat4(rotation)).y;
    let m = matrix::trs(vec3(position), euler(v3(0.0, euler_y, 0.0)), Vec3::ONE);
    for (i, p) in points.iter().enumerate() {
        let mut v = arr(matrix::multiply_point(&m, vec3(*p)));
        v[1] = env.water_level(v);
        world_anchors[i] = v;
    }
    let y = points[0][1];
    let num = ((world_anchors[0][1] as f64 + world_anchors[1][1] as f64 + world_anchors[2][1] as f64) / 3.0 - y as f64) as f32;
    let y2 = position[1];
    let (x, y3) = (c.range[0], c.range[1]);
    // Compared unstored: the sums stay double.
    let lo = num as f64 + x as f64;
    let hi = num as f64 + y3 as f64;
    let y2d = y2 as f64;
    if y2d > lo && y2d < hi {
        let num2 = num - y2;
        let lv = env.linear_velocity(ent);
        let num3 = (num2 as f64 * c.spring_force as f64) as f32;
        let num4 = ((0.0 - lv[1] as f64) * c.spring_damping as f64) as f32;
        env.add_force_y(ent, (num3 as f64 + num4 as f64) as f32, c.force_mode);
    }
    if y2d > hi {
        let desired = euler(v3(c.in_air_desired_pitch, euler_y, 0.0));
        set_gains(pid, c.in_air_pid)?;
        let w = env.angular_velocity(ent);
        let torque = pid.compute_required_angular_acceleration(quat4(rotation), desired, vec3(w), fixed_dt);
        env.add_torque_acceleration(ent, arr(torque));
    } else if y2d > lo {
        let a = *world_anchors;
        let vector2 = cross(sub(a[1], a[0]), sub(a[2], a[0]));
        let rhs = sub(a[2], a[1]);
        let desired = look_rotation(vec3(cross(vector2, rhs)), vec3(vector2));
        set_gains(pid, c.wave_pid)?;
        let w = env.angular_velocity(ent);
        let mut torque = arr(pid.compute_required_angular_acceleration(quat4(rotation), desired, vec3(w), fixed_dt));
        torque[1] = 0.0;
        env.add_torque_acceleration(ent, torque);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_on_still_water() {
        let d = RowboatDrag::default();
        let r = update_drag(&d, true, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 1.0);
        assert_eq!(r.angular, 0.5);
        // zero velocity normalises to zero: dot 0 -> InverseLerp(0.98, 0.92, 0) = 1.
        assert_eq!(r.linear, (0.2f32 as f64 + 0.8f32 as f64) as f32 + 1.0);
        let r = update_drag(&d, true, [0.0, 0.0, 5.0], [0.0, 0.0, 1.0], 0.5);
        assert_eq!(r.angular, 1.0);
        assert_eq!(r.linear, (0.2f32 as f64 + 0.8f32 as f64 * 0.5) as f32);
    }

    #[test]
    fn eligibility_and_stationary() {
        assert!(engine_on_eligible(true, false, 0.1));
        assert!(!engine_on_eligible(true, true, 0.1));
        assert!(rowboat_determine_if_stationary([0.1, 0.0, 0.1], false));
        assert!(!rowboat_determine_if_stationary([1.0, 0.0, 0.0], false));
    }
}
