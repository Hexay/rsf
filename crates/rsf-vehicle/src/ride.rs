//! `Bike` (motorbikes, pedal bikes) and `Snowmobile`: one driver's input, engine requirements
//! (a driver), the fixed-update fuel burn.

use crate::engine::{self, EngineState};
use crate::env::{Env, get_speed, has_driver, is_driver, traced};
use crate::flags::{RESERVED6, RESERVED8};
use crate::input::{InputState, button};
use crate::math::{clamp, clamp01, lerp};
use crate::{Kind, Vehicle};

/// The single-driver ground vehicles' input and prefab fields.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Ride {
    /// `_steer`, `_throttle`, `_brake` (the setters clamp).
    pub steer: f32,
    pub throttle: f32,
    pub brake: f32,
    /// `timeSinceLastUsed` set: the `Time.time` it was zeroed at.
    pub last_used: f32,
    pub idle_fuel_per_sec: f32,
    pub max_fuel_per_sec: f32,
    /// Bike: `hasBell`, `timeSinceBellDing`'s zero time.
    pub has_bell: bool,
    pub bell_ding: f32,
    pub hop: crate::hop::Hop,
    /// A human-powered bike (`CanSprint`): `sprintTime`, `sprintRegenTime`.
    pub sprint: Option<(f32, f32)>,
    /// `SprintPercentRemaining` (1 at `ServerInit`), `wasWantingSlopeSprint`.
    pub sprint_left: f32,
    pub slope_sprint: bool,
    /// Bike: `inBurnoutMode`, and its PD stabilisers' memory (physx mode).
    pub burnout: bool,
    pub stab: crate::bike_port::BikeStab,
}

fn name(v: &Vehicle, m: &'static str) -> &'static str {
    match (v.kind, m) {
        (Kind::Snowmobile, "PlayerServerInput") => "Snowmobile.PlayerServerInput",
        (Kind::Snowmobile, "MeetsEngineRequirements") => "Snowmobile.MeetsEngineRequirements",
        (Kind::Snowmobile, _) => "Snowmobile.OnEngineStartFailed",
        (_, "PlayerServerInput") => "Bike.PlayerServerInput",
        (_, "MeetsEngineRequirements") => "Bike.MeetsEngineRequirements",
        _ => "Bike.OnEngineStartFailed",
    }
}

/// port: Bike.PlayerServerInput
/// port: Snowmobile.PlayerServerInput
pub fn player_server_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    traced(env, name(v, "PlayerServerInput"), Some(v.id), &[], |env| {
        if !is_driver(env, v.id, player) {
            return;
        }
        v.ride.last_used = env.time();
        v.ride.steer = clamp(input.steer(v.ride.steer), -1.0, 1.0);
        let speed = get_speed(env, "GroundVehicle.GetSpeed", v.id);
        if v.kind == Kind::Snowmobile {
            let pedal = input.pedal();
            let (t, b) = if speed > 3.0 && pedal < -0.1 { (0.0, -pedal) } else { (pedal, 0.0) };
            v.ride.throttle = clamp(t, -1.0, 1.0);
            v.ride.brake = clamp(b, 0.0, 1.0);
        } else {
            let (fwd, back) = (input.is_down(button::FORWARD), input.is_down(button::BACKWARD));
            v.ride.brake = 0.0;
            if speed > 3.0 {
                v.ride.throttle = if fwd { 1.0 } else { 0.0 };
                v.ride.brake = if back { 1.0 } else { 0.0 };
            } else {
                v.ride.throttle = if fwd { 1.0 } else if back { -1.0 } else { 0.0 };
            }
            set_flag(env, v, RESERVED6, input.is_down(button::SPRINT));
            set_flag(env, v, RESERVED8, input.is_down(button::DUCK));
        }
        if engine::state(v) == EngineState::Off && input.start_press() {
            engine::try_start_engine(env, v, player);
        }
        let now = env.time();
        if v.kind != Kind::Snowmobile && v.ride.has_bell && input.just_pressed(button::FIRE_PRIMARY) && now - v.ride.bell_ding > 1.0 {
            env.client_rpc(v.id, "RingBell", None);
            v.ride.bell_ding = now;
        }
        if v.ride.hop.has && input.just_pressed(button::FIRE_SECONDARY) && crate::hop::can_bunny_hop(env, v) {
            crate::hop::do_bunny_hop(env, v);
        }
    })
}

/// `SprintInput` / `DuckInput` / `IsBunnyhopping` setters: a flag scope only on a change.
pub(crate) fn set_flag(env: &mut dyn Env, v: &mut Vehicle, flag: i32, on: bool) {
    if (v.flags & flag != 0) != on {
        if on { env.set_flags(v, flag, 0) } else { env.set_flags(v, 0, flag) }
    }
}

/// port: Bike.MeetsEngineRequirements
/// port: Snowmobile.MeetsEngineRequirements
pub fn meets_engine_requirements(env: &mut dyn Env, v: &Vehicle) -> bool {
    traced(env, name(v, "MeetsEngineRequirements"), Some(v.id), &[], |env| has_driver(env, v.id))
}

/// port: Bike.OnEngineStartFailed
/// port: Snowmobile.OnEngineStartFailed
pub fn on_engine_start_failed(env: &mut dyn Env, v: &Vehicle) {
    traced(env, name(v, "OnEngineStartFailed"), Some(v.id), &[], |env| env.client_rpc(v.id, "EngineStartFailed", None))
}

/// port: Bike.get_ThrottleInput — 0 unless the engine is on (Snowmobile's is the same).
pub fn throttle_input(v: &Vehicle) -> f32 {
    if v.kind == Kind::Bike {
        rsf_vectors::cover::hit("Bike.get_ThrottleInput");
    }
    if engine::state(v) == EngineState::On { v.ride.throttle } else { 0.0 }
}

/// port: Bike.VehicleFixedUpdate — BaseVehicle's `Reserved7`, a
/// snowmobile's terrain drag, the terrain check, the fuel burn while `On`, a pedal bike's sprint,
/// `CheckEngineState`, the sprint's regen and `IsSprinting`; physics is the engine's.
/// port: Snowmobile.VehicleFixedUpdate
pub fn fixed_update(env: &mut dyn Env, v: &mut Vehicle) {
    fixed_update_head(env, v);
    crate::terrain::snowmobile_drag(env, v);
    fixed_update_tail(env, v);
    crate::hop::end_bunny_hop(env, v);
}

/// `base.VehicleFixedUpdate()`: what runs before `carPhysics.FixedUpdate` (a PhysX bike's, between the halves).
pub fn fixed_update_head(env: &mut dyn Env, v: &mut Vehicle) {
    crate::base::stationary_scope(env, v, false);
}

/// `carPhysics.IsGrounded()` once CarPhysics runs (physx mode), else the env's answer.
pub(crate) fn grounded(env: &mut dyn Env, v: &Vehicle) -> bool {
    v.car.physics.as_ref().map_or_else(|| env.is_grounded(v.id), crate::car_physics_update::is_grounded)
}

/// From `serverTerrainHandler.FixedUpdate()` on.
pub fn fixed_update_tail(env: &mut dyn Env, v: &mut Vehicle) {
    crate::terrain::fixed_update(env, v);
    let dt = f64::from(env.fixed_dt());
    let mut sprinting = false;
    if v.flags & crate::flags::ON != 0 {
        v.ride.burnout = false;
        let rate = lerp(v.ride.idle_fuel_per_sec, v.ride.max_fuel_per_sec, throttle_input(v).abs());
        engine::tick_fuel(env, v, rate);
        if let Some((time, _)) = v.ride.sprint
            && grounded(env, v)
            && wants_sprint(env, v)
        {
            v.ride.sprint_left = clamp01((f64::from(v.ride.sprint_left) - dt / f64::from(time)) as f32);
            sprinting = v.ride.sprint_left > 0.0;
        }
        // PoweredBy.Fuel: no sprint
        let wants_burnout = v.flags & RESERVED8 != 0 || (throttle_input(v) > 0.0 && v.ride.brake > 0.0);
        if v.ride.sprint.is_none() && wants_burnout && grounded(env, v) {
            v.ride.burnout = true;
        }
    }
    engine::check_engine_state(env, v);
    if let Some((_, regen)) = v.ride.sprint {
        if !sprinting && v.ride.sprint_left < 1.0 {
            v.ride.sprint_left = clamp01((f64::from(v.ride.sprint_left) + dt / f64::from(regen)) as f32);
        }
        set_flag(env, v, RESERVED9, sprinting);
    }
}

/// `Bike.Flag_IsSprinting`
const RESERVED9: i32 = 0x2_0000;

/// port: Bike.WantsSprint — sprint held, or slow, pedalling and pointing downhill (`localEulerAngles.x`
/// past −23°, held until −18°).
fn wants_sprint(env: &mut dyn Env, v: &mut Vehicle) -> bool {
    let speed = get_speed(env, "GroundVehicle.GetSpeed", v.id);
    if v.flags & RESERVED6 != 0 {
        return true;
    }
    if speed > 5.0 || throttle_input(v) <= 0.5 || v.ride.brake > 0.0 {
        return false;
    }
    let mut x = env.pitch(v.id);
    if x > 180.0 {
        x -= 360.0;
    }
    v.ride.slope_sprint = if v.ride.slope_sprint { x <= -18.0 } else { x <= -23.0 };
    v.ride.slope_sprint
}
