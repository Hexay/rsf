//! `RidableHorse.PlayerServerInput`: the driver's `PlayerHorseInputProvider` (throttle, steer),
//! the sprint press/release/hold gaits and the DUCK double tap.

use crate::Vehicle;
use crate::env::{Env, is_driver, traced};
use crate::horse::{DOUBLE_TAP, GAIT_INTERVAL, GALLOP};
use crate::input::{InputState, button};

/// `PlayerHorseInputProvider.GetSteerInput`: LEFT −1, else RIGHT 1.
fn steer_input(input: &InputState) -> f32 {
    if input.is_down(button::LEFT) {
        -1.0
    } else if input.is_down(button::RIGHT) {
        1.0
    } else {
        0.0
    }
}

/// port: RidableHorse.PlayerServerInput (the driver's `PlayerHorseInputProvider`).
pub fn player_server_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    let swimming = crate::horse_move::swimming(v);
    traced(env, "RidableHorse.PlayerServerInput", Some(v.id), &[], |env| {
        if !is_driver(env, v.id, player) {
            return;
        }
        let now = env.time();
        let h = &mut v.horse;
        h.throttle = input.pedal();
        h.steer = steer_input(input);
        if h.steer == 1.0 || h.steer == -1.0 {
            if h.steer_down == 0.0 {
                h.steer_down = now;
            }
        } else {
            h.steer_down = 0.0;
        }
        h.forward_down = h.throttle == 1.0;
        h.backward_down = h.throttle == -1.0;
        let held = input.is_down(button::SPRINT);
        if input.just_pressed(button::SPRINT) {
            h.increment_gait(held, swimming);
        }
        if input.just_released(button::SPRINT) && h.gait == GALLOP {
            h.retrograde_gait();
        }
        if held {
            if h.sprint_hold == 0.0 {
                h.sprint_hold = now;
            }
            if now - h.sprint_hold >= GAIT_INTERVAL && h.gait < 3 {
                h.sprint_hold = now;
                h.increment_gait(true, swimming);
            }
        } else {
            h.sprint_hold = 0.0;
        }
        h.duck_down = input.is_down(button::DUCK);
        if input.just_released(button::DUCK) {
            h.duck_double_tapped = now - h.last_duck_tap <= DOUBLE_TAP;
            h.last_duck_tap = now;
        } else if h.duck_double_tapped {
            h.duck_double_tapped = false;
        }
    })
}
