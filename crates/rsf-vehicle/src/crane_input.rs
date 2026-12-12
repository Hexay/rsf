//! `MagnetCrane`'s driver input and engine requirements (the tick: [`crate::crane_port`]).

use crate::engine::{self, EngineState};
use crate::env::{Env, get_speed, has_driver, is_driver, traced};
use crate::input::{InputState, button};
use crate::Vehicle;

/// port: MagnetCrane.MeetsEngineRequirements
pub fn meets_engine_requirements(env: &mut dyn Env, v: &Vehicle) -> bool {
    traced(env, "MagnetCrane.MeetsEngineRequirements", Some(v.id), &[], |env| has_driver(env, v.id))
}

/// port: MagnetCrane.PlayerServerInput — any button starts an engine that is off; while on,
/// SPRINT drives the treads, else LEFT/RIGHT yaw and FORWARD/BACKWARD raise the arm.
pub fn player_server_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    traced(env, "MagnetCrane.PlayerServerInput", Some(v.id), &[], |env| {
        if !is_driver(env, v.id, player) {
            return;
        }
        let c = &mut v.crane;
        (c.throttle_input, c.steer_input, c.extension_input, c.yaw_input, c.raise_arm_input) = (0.0, 0.0, 0.0, 0.0, 0.0);
        match engine::state(v) {
            // TODO(exact): IsAnyDown masks out InputState.SwallowedButtons.
            EngineState::Off if input.buttons != 0 => engine::try_start_engine(env, v, player),
            EngineState::On => on_input(env, v, input),
            _ => {}
        }
        let c = &mut v.crane;
        c.handbrake_on = c.throttle_input == 0.0 && c.steer_input == 0.0;
    });
}

// TODO(exact): RELOAD's Magnet.SetMagnetEnabled toggle (ours ports no magnet), and DUCK's yaw
// home from animator.GetFloat(yawParam).
fn on_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState) {
    let down = |b| input.is_down(b);
    if down(button::SPRINT) {
        let speed = get_speed(env, "GroundVehicle.GetSpeed", v.id);
        let c = &mut v.crane;
        let num2 = if down(button::FORWARD) { 1.0 } else if down(button::BACKWARD) { -1.0 } else { 0.0 };
        (c.throttle_input, c.brake_input) = if speed > 1.0 && num2 < 0.0 {
            (0.0, -num2)
        } else if speed < -1.0 && num2 > 0.0 {
            (0.0, num2)
        } else {
            (num2, 0.0)
        };
        if down(button::RIGHT) {
            c.steer_input = -1.0;
        }
        if down(button::LEFT) {
            c.steer_input = 1.0;
        }
    } else {
        let c = &mut v.crane;
        if down(button::LEFT) {
            c.yaw_input = 1.0;
        } else if down(button::RIGHT) {
            c.yaw_input = -1.0;
        }
        if down(button::FORWARD) {
            c.raise_arm_input = 1.0;
        } else if down(button::BACKWARD) {
            c.raise_arm_input = -1.0;
        }
    }
    let c = &mut v.crane;
    if down(button::FIRE_PRIMARY) {
        c.extension_input = 1.0;
    }
    if down(button::FIRE_SECONDARY) {
        c.extension_input = -1.0;
    }
}
