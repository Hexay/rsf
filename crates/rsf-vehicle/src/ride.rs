//! `Bike` (motorbikes, pedal bikes) and `Snowmobile`: one driver's input, engine requirements
//! (a driver), the fixed-update fuel burn.

use crate::engine::{self, EngineState};
use crate::env::{Env, get_speed, has_driver, is_driver, traced};
use crate::flags::{RESERVED6, RESERVED8};
use crate::input::{InputState, button};
use crate::math::{clamp, lerp};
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

/// port: Bike.PlayerServerInput / Snowmobile.PlayerServerInput — `DoBunnyHop` (physics) is not
/// ported.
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
            engine::try_start_engine(env, v);
        }
        let now = env.time();
        if v.kind != Kind::Snowmobile && v.ride.has_bell && input.just_pressed(button::FIRE_PRIMARY) && now - v.ride.bell_ding > 1.0 {
            env.client_rpc(v.id, "RingBell", None);
            v.ride.bell_ding = now;
        }
    })
}

/// `SprintInput` / `DuckInput` setters: a flag scope only on a change.
fn set_flag(env: &mut dyn Env, v: &mut Vehicle, flag: i32, on: bool) {
    if (v.flags & flag != 0) != on {
        if on { env.set_flags(v, flag, 0) } else { env.set_flags(v, 0, flag) }
    }
}

/// port: Bike.MeetsEngineRequirements / Snowmobile.MeetsEngineRequirements
pub fn meets_engine_requirements(env: &mut dyn Env, v: &Vehicle) -> bool {
    traced(env, name(v, "MeetsEngineRequirements"), Some(v.id), &[], |env| has_driver(env, v.id))
}

/// port: Bike.OnEngineStartFailed / Snowmobile.OnEngineStartFailed
pub fn on_engine_start_failed(env: &mut dyn Env, v: &Vehicle) {
    traced(env, name(v, "OnEngineStartFailed"), Some(v.id), &[], |env| env.client_rpc(v.id, "EngineStartFailed", None))
}

/// `ThrottleInput`: 0 unless the engine is on.
pub fn throttle_input(v: &Vehicle) -> f32 {
    if engine::state(v) == EngineState::On { v.ride.throttle } else { 0.0 }
}

/// port: Bike.VehicleFixedUpdate / Snowmobile.VehicleFixedUpdate — BaseVehicle's `Reserved7`, a
/// snowmobile's terrain drag, the terrain check, the fuel burn while `On` and `CheckEngineState`;
/// physics and sprint are the engine's.
pub fn fixed_update(env: &mut dyn Env, v: &mut Vehicle) {
    crate::base::stationary_scope(env, v, false);
    crate::terrain::snowmobile_drag(env, v);
    crate::terrain::fixed_update(env, v);
    if v.flags & crate::flags::ON != 0 {
        let rate = lerp(v.ride.idle_fuel_per_sec, v.ride.max_fuel_per_sec, throttle_input(v).abs());
        engine::tick_fuel(env, v, rate);
    }
    engine::check_engine_state(env, v);
}
