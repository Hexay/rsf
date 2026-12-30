//! `Kayak` (a BaseBoat without an engine): the paddlers' `DriverInput` — per-seat cooldowns, the
//! `OnPaddled` RPC and the strokes (`Env::paddle_stroke`) — and `VehicleFixedUpdate`'s
//! `fixedDragUpdate` (a `TimeCachedValue`: 0.5 s plus a `Random.Range(0, 0.2)` draw per refresh).

use crate::Vehicle;
use crate::env::{Env, is_driver, traced};
use crate::input::{InputState, button};

/// `maxPaddleFrequency` (truth: 0.5 on the one kayak prefab).
const MAX_PADDLE_FREQUENCY: f32 = 0.5;
/// `fixedDragUpdate`'s `refreshCooldown` / `refreshRandomRange`.
const DRAG_COOLDOWN: f32 = 0.5;
const DRAG_RANDOM: f32 = 0.2;
/// The census site: the generic `TimeCachedValue<T>.Get` is not patched, so its draw logs under
/// the Unity message (kayak capture, f34).
pub const DRAG_SITE: &str = "ServerMgr.FixedUpdate";

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Kayak {
    /// `playerPaddleCooldowns`' stored `Time.time` per seat (never paddled: 0).
    pub paddled: [f32; 2],
    /// `timeSinceLastUsed`'s stored `Time.time` (`ServerInit`, every driver input).
    pub last_used: f32,
    /// `fixedDragUpdate` once created and run: its cooldown's stored `Time.time`, the cached drag.
    pub drag: Option<(f32, f32)>,
}

/// `OnPaddled`'s direction: 0 left, 1 right, 2 left back, 3 right back.
fn paddle_dir(input: &InputState) -> Option<i32> {
    let back = input.is_down(button::BACKWARD);
    if input.is_down(button::LEFT) || input.is_down(button::FIRE_PRIMARY) {
        Some(if back { 2 } else { 0 })
    } else if input.is_down(button::RIGHT) || input.is_down(button::FIRE_SECONDARY) {
        Some(if back { 3 } else { 1 })
    } else {
        None
    }
}

/// port: BaseBoat.PlayerServerInput — the driver check (both kayak seats drive), then
/// `Kayak.DriverInput`.
pub fn player_server_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    if is_driver(env, v.id, player) {
        driver_input(env, v, input, player);
    }
}

/// port: Kayak.DriverInput
fn driver_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    traced(env, "Kayak.DriverInput", Some(v.id), &[], |env| {
        let now = env.time();
        v.kayak.last_used = now;
        if !env.holding_paddle(player) {
            return;
        }
        let Some(seat) = env.seat_index(v.id, player).filter(|&s| s < 2) else { return };
        if now - v.kayak.paddled[seat] <= MAX_PADDLE_FREQUENCY {
            return;
        }
        if let Some(dir) = paddle_dir(input) {
            env.paddle_stroke(v.id, seat, dir);
            env.client_rpc_i32_pair(v.id, "OnPaddled", dir, seat as i32);
            v.kayak.paddled[seat] = now;
            if dir < 2 {
                env.paddle_steer(v.id);
            }
        }
    })
}

/// port: Kayak.CalculateDesiredDrag
fn desired_drag(mounted: i32) -> f32 {
    match mounted {
        0 => 1.0,
        1 => 0.05,
        _ => 0.1,
    }
}

/// port: Kayak.VehicleFixedUpdate — BaseBoat's (no engine: the input it zeroes is unused here;
/// BaseVehicle's `Reserved7` scope; a flipped one's riders leave), then `fixedDragUpdate.Get(false)`. The tutorial
/// cinematic is not ported.
pub fn fixed_update(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "Kayak.VehicleFixedUpdate", Some(v.id), &[], |env| {
        crate::base::stationary_scope(env, v, false);
        if !env.skips_boat_update(v.id) && env.any_mounted(v.id) && crate::boat::is_flipped(env, v.id) {
            env.dismount_all_players(v.id);
        }
        let now = env.time();
        if let Some((_, drag)) = v.kayak.drag.filter(|&(zero, _)| now - zero < DRAG_COOLDOWN) {
            return env.set_linear_drag(v.id, drag);
        }
        let r = 0.0 - env.random_range_at(DRAG_SITE, 0.0, DRAG_RANDOM);
        let drag = desired_drag(env.num_mounted(v.id));
        v.kayak.drag = Some((now - r, drag));
        env.set_linear_drag(v.id, drag);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paddle_directions() {
        let st = |b: i32| InputState { buttons: b, ..Default::default() };
        assert_eq!(paddle_dir(&st(button::LEFT)), Some(0));
        assert_eq!(paddle_dir(&st(button::FIRE_SECONDARY)), Some(1));
        assert_eq!(paddle_dir(&st(button::LEFT | button::BACKWARD)), Some(2));
        assert_eq!(paddle_dir(&st(button::RIGHT | button::BACKWARD)), Some(3));
        assert_eq!(paddle_dir(&st(button::LEFT | button::RIGHT)), Some(0));
        assert_eq!(paddle_dir(&st(button::FORWARD)), None);
    }

    #[test]
    fn drag_by_riders() {
        assert_eq!([desired_drag(0), desired_drag(1), desired_drag(2)], [1.0, 0.05, 0.1]);
    }
}
