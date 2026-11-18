//! `BatteringRam`: the driver's input, engine requirements and the fixed-update fuel burn. The
//! door, the swing and the wheels are the server's (`vehicle::siege`, `ram_attack`) and physics.

use crate::engine::{self, EngineState};
use crate::env::{Env, get_speed, has_driver, is_driver, traced};
use crate::input::{InputState, button};
use crate::math::lerp;
use crate::{Vehicle, flags};

/// port: BatteringRam.PlayerServerInput — a FORWARD/BACKWARD press starts an engine that is off;
/// while on: throttle ±1 (reversing above 1 m/s brakes instead), steer from LEFT/RIGHT.
pub fn player_server_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    traced(env, "BatteringRam.PlayerServerInput", Some(v.id), &[], |env| {
        if !is_driver(env, v.id, player) {
            return;
        }
        v.ride.throttle = 0.0;
        v.ride.brake = 0.0;
        match engine::state(v) {
            EngineState::Off => {
                if input.start_press() {
                    engine::try_start_engine(env, v, player);
                }
            }
            EngineState::On => {
                let num = input.pedal();
                if get_speed(env, "GroundVehicle.GetSpeed", v.id) > 1.0 && num < -0.1 {
                    v.ride.brake = -num;
                } else {
                    v.ride.throttle = num;
                }
                v.ride.steer = if input.is_down(button::LEFT) {
                    -1.0
                } else if input.is_down(button::RIGHT) {
                    1.0
                } else {
                    0.0
                };
            }
            _ => {}
        }
    })
}

/// port: BatteringRam.MeetsEngineRequirements
pub fn meets_engine_requirements(env: &mut dyn Env, v: &Vehicle) -> bool {
    traced(env, "BatteringRam.MeetsEngineRequirements", Some(v.id), &[], |env| has_driver(env, v.id))
}

/// port: BatteringRam.OnEngineStartFailed
pub fn on_engine_start_failed(env: &mut dyn Env, v: &Vehicle) {
    traced(env, "BatteringRam.OnEngineStartFailed", Some(v.id), &[], |env| env.client_rpc(v.id, "EngineStartFailed", None))
}

/// `GetThrottleInput` (`Clamp(throttleInput, -1, 1)`, not gated on the engine).
pub fn throttle_input(v: &Vehicle) -> f32 {
    v.ride.throttle.clamp(-1.0, 1.0)
}

/// port: BatteringRam.VehicleFixedUpdate — BaseVehicle's `Reserved7`, BaseSiegeWeapon's terrain
/// check, `CheckEngineState`, inputs cleared without a driver or engine, the fuel burn while on.
/// The door joint and `CarPhysics` are physics.
pub fn fixed_update(env: &mut dyn Env, v: &mut Vehicle) {
    crate::base::stationary_scope(env, v, false);
    crate::terrain::fixed_update(env, v);
    engine::check_engine_state(env, v);
    if !has_driver(env, v.id) || v.flags & flags::ON == 0 {
        v.ride.throttle = 0.0;
        v.ride.steer = 0.0;
    }
    if engine::state(v) == EngineState::On {
        let rate = lerp(v.ride.idle_fuel_per_sec, v.ride.max_fuel_per_sec, throttle_input(v).abs());
        engine::tick_fuel(env, v, rate);
    }
}
