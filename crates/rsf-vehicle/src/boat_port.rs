//! `MotorRowboat` / `BaseBoat` drag and correction forces, `WaterInflatable` and small `CargoShip`
//! answers (their .cs files). Breadth pass: unwired. Float expressions evaluate in double and round
//! at the store (Mono).

use rsf_unity::arr::{arr, arr4, cross, distance, dot, magnitude, normalized, quat4, sqr_magnitude, sub, vec3};
use rsf_unity::unity::{euler, euler_angles, look_rotation};
use rsf_physics::v3;

use crate::crane::NegativeGain;
use crate::math::{Quat, V3, inverse_lerp};
use crate::pid::PidQuat;

const ON: i32 = 0x2;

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
    /// `Matrix4x4.TRS(position, yaw, one).MultiplyPoint(local)`
    fn trs_multiply_point(&mut self, position: V3, yaw: Quat, local: V3) -> V3;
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
    // TODO(exact): Matrix4x4.TRS + MultiplyPoint are not in rsf-unity; the env answers them.
    let yaw = arr4(euler(v3(0.0, euler_y, 0.0)));
    for (i, p) in points.iter().enumerate() {
        let mut v = env.trs_multiply_point(position, yaw, *p);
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

/// `WaterInflatable`'s fixed-update state and tuning.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Inflatable {
    pub max_speed: f32,
    pub head_space_check_radius: f32,
    pub has_head_space_check: bool,
    pub prev_sleeping: bool,
    pub force_clipping_check: bool,
    pub last_clip_check_position: V3,
}

impl Default for Inflatable {
    fn default() -> Self {
        Self { max_speed: 3.0, head_space_check_radius: 0.4, has_head_space_check: false, prev_sleeping: false, force_clipping_check: false, last_clip_check_position: [0.0; 3] }
    }
}

pub trait InflatableEnv {
    /// `base.VehicleFixedUpdate()` (BaseVehicle's).
    fn base_vehicle_fixed_update(&mut self, ent: u64);
    fn body_is_sleeping(&mut self, ent: u64) -> bool;
    /// `buoyancy.Wake()` when there is a buoyancy.
    fn buoyancy_wake(&mut self, ent: u64);
    fn linear_velocity(&mut self, ent: u64) -> V3;
    /// `rigidBody.linearVelocity = Vector3.ClampMagnitude(v, max)`
    fn clamp_velocity(&mut self, ent: u64, max: f32);
    fn any_mounted(&mut self, ent: u64) -> bool;
    fn position(&mut self, ent: u64) -> V3;
    fn set_position(&mut self, ent: u64, pos: V3);
    /// `GamePhysics.CheckSphere(headSpaceCheckPosition.position, r, 1218511105, Ignore)`
    fn head_space_blocked(&mut self, ent: u64, radius: f32) -> bool;
    /// `GetDismountPosition(GetMounted(), out _)`
    fn has_dismount_position(&mut self, ent: u64) -> bool;
    fn dismount_all_players(&mut self, ent: u64);
}

/// port: WaterInflatable.VehicleFixedUpdate
pub fn inflatable_vehicle_fixed_update(env: &mut dyn InflatableEnv, ent: u64, w: &mut Inflatable) {
    env.base_vehicle_fixed_update(ent);
    let flag = env.body_is_sleeping(ent);
    if w.prev_sleeping && !flag {
        env.buoyancy_wake(ent);
    }
    w.prev_sleeping = flag;
    if magnitude(env.linear_velocity(ent)) > w.max_speed {
        // TODO(exact): Vector3.ClampMagnitude is not in rsf-unity; the env clamps.
        env.clamp_velocity(ent, w.max_speed);
    }
    if !env.any_mounted(ent) || !w.has_head_space_check {
        return;
    }
    let position = env.position(ent);
    let half = w.head_space_check_radius as f64 * 0.5;
    let beyond = (distance(position, w.last_clip_check_position) as f64).partial_cmp(&half) == Some(std::cmp::Ordering::Greater);
    if !w.force_clipping_check && !beyond {
        return;
    }
    w.force_clipping_check = false;
    if env.head_space_blocked(ent, w.head_space_check_radius) {
        if !env.has_dismount_position(ent) {
            env.set_position(ent, w.last_clip_check_position);
        }
        env.dismount_all_players(ent);
    }
    w.last_clip_check_position = position;
}

/// port: WaterInflatable.LowPriorityCheck — `buoyancy.LowPriorityCheck(AnyMounted())`.
pub fn inflatable_low_priority_check(any_mounted: bool, buoyancy_low_priority_check: &mut dyn FnMut(bool)) {
    buoyancy_low_priority_check(any_mounted);
}

/// A `BaseVehicle` the inflatable touched: `(HasDriver(), IsMoving(), flags)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Toucher {
    pub has_driver: bool,
    pub is_moving: bool,
    pub flags: i32,
}

fn gibs(t: &Toucher) -> bool {
    t.has_driver || t.is_moving || t.flags & ON != 0
}

/// port: WaterInflatable.OnCollision — `true`: `Kill(DestroyMode.Gib)`. `None`: not a vehicle.
pub fn inflatable_on_collision(hit_vehicle: Option<Toucher>) -> bool {
    hit_vehicle.is_some_and(|t| gibs(&t))
}

/// port: WaterInflatable.OnObjects — `true`: `Kill(DestroyMode.Gib)` (once). `None`: not a vehicle.
pub fn inflatable_on_objects(contents: &[Option<Toucher>]) -> bool {
    contents.iter().flatten().any(gibs)
}

/// port: WaterInflatable.OnEmpty — empty.
pub fn inflatable_on_empty() {}

/// `InvokeRandomized(LowPriorityCheck, 0, 5, 2.5)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InvokeRandomized {
    pub delay: f32,
    pub repeat: f32,
    pub random: f32,
}

/// port: WaterInflatable.ServerInit — after `base.ServerInit()` (`base_server_init`): the centre of
/// mass from `centerOfMass.localPosition` (`set_center_of_mass`), `prevSleeping = false`, and the
/// low-priority check's schedule.
pub fn inflatable_server_init(w: &mut Inflatable, base_server_init: &mut dyn FnMut(), set_center_of_mass: &mut dyn FnMut()) -> InvokeRandomized {
    base_server_init();
    set_center_of_mass();
    w.prev_sleeping = false;
    InvokeRandomized { delay: 0.0, repeat: 5.0, random: 2.5 }
}

/// port: CargoShip.BlocksWaterFor — the ship always blocks water for a player on it.
pub fn cargo_blocks_water_for(_player: u64) -> bool {
    true
}

/// port: CargoShip.GetNetworkTime — `Time.fixedTime`.
pub fn cargo_get_network_time(fixed_time: f32) -> f32 {
    fixed_time
}

/// port: CargoShip.GetLocalVelocityServer — `currentVelocity`.
pub fn cargo_local_velocity_server(current_velocity: V3) -> V3 {
    current_velocity
}

/// port: CargoShip.GetAngularVelocityServer — `Quaternion.Euler(0, currentTurnSpeed, 0)`.
pub fn cargo_angular_velocity_server(current_turn_speed: f32) -> Quat {
    arr4(euler(v3(0.0, current_turn_speed, 0.0)))
}

/// port: CargoShip.GetHackableCrateCount — `children_are_hackable`: each child `is HackableLockedCrate`.
pub fn cargo_hackable_crate_count(children_are_hackable: &[bool]) -> i32 {
    children_are_hackable.iter().filter(|h| **h).count() as i32
}

/// One child the ship gained, as `CargoShip.OnChildAdded` reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CargoChild {
    /// An `RHIB` child: its `localPosition` and the escape-boat point in ship space
    /// (`transform.InverseTransformPoint(escapeBoatPoint.position)`).
    Rhib { local_position: V3, escape_point_local: V3 },
    Other,
}

/// A `BasePlayer` under the child (`GetComponentsInChildren`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardingPlayer {
    pub user_id: u64,
    pub is_bot: bool,
    pub is_npc: bool,
    pub is_connected: bool,
    pub has_clan: bool,
}

/// What `CargoShip.OnChildAdded` does after `base.OnChildAdded(child)`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CargoChildAdded {
    /// `rHIB.SetToKinematic()`
    pub rhib_to_kinematic: bool,
    /// `AddClanScore(ReachedCargoShip)` for these players.
    pub clan_score: Vec<u64>,
}

/// port: CargoShip.OnChildAdded — `boarded` is `boardedPlayerIds`.
pub fn cargo_on_child_added(child: CargoChild, players: &[BoardingPlayer], loading_save: bool, boarded: &mut std::collections::HashSet<u64>) -> CargoChildAdded {
    let mut out = CargoChildAdded::default();
    if loading_save {
        if let CargoChild::Rhib { local_position, escape_point_local } = child
            && distance(local_position, escape_point_local) < 1.0
        {
            out.rhib_to_kinematic = true;
        }
        return out;
    }
    for p in players {
        if !p.is_bot && !p.is_npc && p.is_connected && boarded.insert(p.user_id) && p.has_clan {
            out.clan_score.push(p.user_id);
        }
    }
    out
}

/// port: CargoShip.GetCargoApproachPath — `approach_point`: `OceanPatrolFar[harbor.approachNode]`
/// after `CalculateHarborApproachNodes()`; `None` past the available docking paths.
pub fn cargo_approach_path(index: i32, total_available: i32, approach_point: &mut dyn FnMut(i32) -> V3, harbor_path: &mut dyn FnMut(i32) -> Vec<V3>) -> Option<Vec<V3>> {
    if index >= total_available {
        return None;
    }
    let mut list = vec![approach_point(index)];
    list.extend(harbor_path(index));
    Some(list)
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

    #[test]
    fn inflatable_gibs_on_driven_vehicle() {
        let t = Toucher { has_driver: false, is_moving: false, flags: ON };
        assert!(inflatable_on_collision(Some(t)));
        assert!(!inflatable_on_objects(&[None, Some(Toucher { flags: 0, ..t })]));
    }

    #[test]
    fn cargo_boarding_scores_once() {
        let mut boarded = Default::default();
        let p = BoardingPlayer { user_id: 7, is_bot: false, is_npc: false, is_connected: true, has_clan: true };
        assert_eq!(cargo_on_child_added(CargoChild::Other, &[p], false, &mut boarded).clan_score, vec![7]);
        assert!(cargo_on_child_added(CargoChild::Other, &[p], false, &mut boarded).clan_score.is_empty());
        let r = CargoChild::Rhib { local_position: [0.0; 3], escape_point_local: [0.5, 0.0, 0.0] };
        assert!(cargo_on_child_added(r, &[], true, &mut boarded).rhib_to_kinematic);
        assert_eq!(cargo_hackable_crate_count(&[true, false, true]), 2);
    }
}
