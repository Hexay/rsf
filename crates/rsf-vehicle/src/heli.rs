//! `PlayerHelicopter` (minicopter, scrap transport; `PlayerHelicopterWithFlares`): the pilot's
//! input, engine requirements, the fixed-update default input, night flag and fuel burn.
//! Thrust, wheels and tilt are physics: the engine answers `IsGrounded` and the tilt.

use crate::engine::{self, EngineState};
use crate::env::{Env, has_driver, is_driver, traced};
use crate::flags::RESERVED6;
use crate::input::{InputState, button};
use crate::math::clamp;
use crate::Vehicle;

/// `currentInputState`, the cached animation inputs and the server fields.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Heli {
    pub throttle: f32,
    pub roll: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub ground_control: bool,
    /// `cachedRoll`, `cachedYaw`, `cachedPitch`.
    pub cached: [f32; 3],
    pub last_player_input_time: f32,
    pub last_engine_on_time: f32,
    pub auto_hover: bool,
    pub fuel_per_sec: f32,
    /// `PlayerHelicopterWithFlares` (its `timeSinceFailedFlareRPC` zero time).
    pub flares: bool,
    pub failed_flare_rpc: f32,
    /// `cacheGrounded`: `IsGrounded`'s last answer.
    pub cache_grounded: bool,
    /// `timeSinceLastPush`'s zero time (`ServerInit`: never pushed).
    pub last_push: f32,
    /// `SleepWheels` disabled the wheel colliders (`vehicle.disable_wheels_when_sleeping`, on by
    /// default): no wheel is grounded until `TryWakeWheels`.
    pub wheels_asleep: bool,
    /// The wheels were off through the last physics step: a woken `WheelCollider` reports
    /// `isGrounded` only after a simulate (vanilla h1: woken f68, grounded f70).
    pub wheels_off_last_step: bool,
    /// An `AttackHelicopter`'s fields.
    pub attack: Option<crate::attack_heli::Attack>,
    /// `BaseHelicopter.liftDotMax` (truth).
    pub lift_dot_max: f32,
    /// `rigidBody`'s sleep (`IsValidSAMTarget`).
    pub body: crate::body_sleep::BodySleep,
}

/// `HotAirBalloon.serviceCeiling`'s default (`GetServiceCeiling`).
const SERVICE_CEILING: f32 = 175.0;

/// `BaseHelicopter.MovementUpdate`'s `AddForce(up × mass × g × num2 × hoverForceScale)` as a wake:
/// non-zero iff upright past `liftDotMax` and under `avgTerrainHeight + serviceCeiling`
/// (`avgTerrainHeight` ≥ 0: below the ceiling itself is enough). Otherwise only the throttle
/// lerps' forces or input torques could wake it: not sized here.
fn movement_forces(env: &mut dyn Env, v: &mut Vehicle) {
    match env.lift_pose(v.id) {
        Some((up, y)) if up > v.heli.lift_dot_max && y < SERVICE_CEILING => v.heli.body.add_force(),
        _ => v.heli.body.maybe_woken(),
    }
}

/// `IsGrounded()`: `cacheGrounded` while stationary, else the engine's answer, kept there.
fn is_grounded(env: &mut dyn Env, v: &mut Vehicle) -> bool {
    if v.flags & crate::base::RESERVED7 != 0 {
        let g = v.heli.cache_grounded;
        return traced(env, "PlayerHelicopter.IsGrounded", Some(v.id), &[], |_| g);
    }
    let (id, off) = (v.id, v.heli.wheels_off_last_step);
    let g = traced(env, "PlayerHelicopter.IsGrounded", Some(id), &[], |e| !off && e.is_grounded(id));
    v.heli.cache_grounded = g;
    g
}

impl Heli {
    fn reset_input(&mut self) {
        (self.throttle, self.roll, self.yaw, self.pitch, self.ground_control) = (0.0, 0.0, 0.0, 0.0, false);
    }
}

/// An engine-answered bool, traced as vanilla's `f`.
fn leaf(env: &mut dyn Env, f: &str, ent: Option<u64>, q: fn(&mut dyn Env, u64) -> bool) -> bool {
    traced(env, f, ent, &[], |env| q(env, ent.unwrap_or(0)))
}

fn fire_flare(env: &mut dyn Env, heli: u64) -> bool {
    let flares = env.flares_of(heli);
    leaf(env, "HelicopterFlares.TryFireFlare", flares, |e, id| e.try_fire_flare(id))
}

fn axis(plus: bool, minus: bool) -> f32 {
    f32::from(u8::from(plus)) - f32::from(u8::from(minus))
}

/// port: BaseHelicopter.PlayerServerInput — the driver's `PilotInput` unless hovering; a
/// passenger's input is nothing on these.
pub fn player_server_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    traced(env, "BaseHelicopter.PlayerServerInput", Some(v.id), &[], |env| {
        if is_driver(env, v.id, player) {
            if !v.heli.auto_hover {
                pilot_input(env, v, input, player);
            }
        } else if v.heli.attack.is_some() {
            crate::attack_heli::passenger_input(env, v, input, player);
        }
    })
}

/// port: BaseHelicopter.PilotInput
/// port: PlayerHelicopter.PilotInput
/// port: PlayerHelicopterWithFlares.PilotInput
fn pilot_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    let h = &mut v.heli;
    h.reset_input();
    h.throttle = axis(input.is_down(button::FORWARD), input.is_down(button::BACKWARD) || input.is_down(button::DUCK));
    h.pitch = clamp(input.mouse_dy, -1.0, 1.0);
    h.roll = clamp(-input.mouse_dx, -1.0, 1.0);
    h.yaw = axis(input.is_down(button::RIGHT), input.is_down(button::LEFT));
    h.last_player_input_time = env.time();
    if engine::state(v) == EngineState::Off && input.just_pressed(button::FORWARD) {
        engine::try_start_engine(env, v, player);
    }
    let h = &mut v.heli;
    h.ground_control = input.is_down(button::DUCK);
    if h.ground_control {
        h.roll = 0.0;
        h.throttle = axis(input.is_down(button::FORWARD), input.is_down(button::BACKWARD));
    }
    h.cached = [h.roll, h.yaw, h.pitch];
    if h.flares && engine::state(v) == EngineState::On && input.just_pressed(button::FIRE_SECONDARY) && !fire_flare(env, v.id) {
        let now = env.time();
        if now - v.heli.failed_flare_rpc > 1.0 {
            env.client_rpc_player(v.id, "ClientFlareFireFailed", player);
            v.heli.failed_flare_rpc = now;
        }
    }
    if v.heli.attack.is_some() {
        crate::attack_heli::pilot_input(env, v, input, player);
    }
}

/// port: PlayerHelicopter.MeetsEngineRequirements
pub fn meets_engine_requirements(env: &mut dyn Env, v: &Vehicle) -> bool {
    traced(env, "PlayerHelicopter.MeetsEngineRequirements", Some(v.id), &[], |env| {
        if v.heli.auto_hover {
            return true;
        }
        if engine::state(v) == EngineState::Off {
            return has_driver(env, v.id);
        }
        has_driver(env, v.id) || env.time() <= v.heli.last_player_input_time + 1.0
    })
}

/// port: PlayerHelicopter.OnEngineStartFailed — nothing.
pub fn on_engine_start_failed(env: &mut dyn Env, v: &Vehicle) {
    traced(env, "PlayerHelicopter.OnEngineStartFailed", Some(v.id), &[], |_| ())
}

/// port: PlayerHelicopter.OnFlagsChanged — the time of every flag change with the engine off.
pub fn on_flags_changed(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "PlayerHelicopter.OnFlagsChanged", Some(v.id), &[], |env| {
        if engine::state(v) == EngineState::Off {
            v.heli.last_engine_on_time = env.time();
        }
    })
}

/// port: PlayerHelicopter.SetDefaultInputState — on the ground nothing; a driver levels the tilt
/// (`Dot(up, right)`, `Dot(up, forward)` from the engine); none: throttle −1.
pub fn set_default_input_state(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "PlayerHelicopter.SetDefaultInputState", Some(v.id), &[], |env| {
        v.heli.reset_input();
        v.heli.cached = [0.0; 3];
        if is_grounded(env, v) {
            return;
        }
        if has_driver(env, v.id) {
            let (right, forward) = env.up_dots(v.id);
            v.heli.roll = f32::from(u8::from(right < 0.0)) - f32::from(u8::from(right > 0.0));
            v.heli.pitch = if forward < 0.0 { -1.0 } else if forward > 0.0 { 1.0 } else { 0.0 };
        } else {
            v.heli.throttle = -1.0;
        }
    })
}

/// port: PlayerHelicopter.VehicleFixedUpdate — the stale
/// input reset, `MovementUpdate`'s grounded checks (engine on) or the handbrake's (no driver),
/// `Reserved6` = night, `CheckEngineState`, then `TickFuel(fuelPerSec)`; forces and wheels are
/// physics. First `TryWakeWheels` / `SleepWheels` on the last step's `Reserved7`.
/// port: BaseHelicopter.VehicleFixedUpdate
pub fn fixed_update(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "PlayerHelicopter.VehicleFixedUpdate", Some(v.id), &[], |env| {
        v.heli.wheels_off_last_step = v.heli.wheels_asleep;
        v.heli.wheels_asleep = v.flags & crate::base::RESERVED7 != 0;
        crate::base::stationary_scope(env, v, false);
        if env.time() > v.heli.last_player_input_time + 0.5 {
            set_default_input_state(env, v);
        }
        if v.flags & crate::flags::ON != 0 {
            let grounded = is_grounded(env, v);
            if grounded {
                // ApplyForceAtWheels: WheelCollider torques
                v.heli.body.maybe_woken();
            }
            if !v.heli.ground_control || !is_grounded(env, v) {
                movement_forces(env, v);
            }
        } else if !has_driver(env, v.id) && env.time() - v.heli.last_push > 2.0 {
            // ApplyHandbrake: its `Sleep()` follows recent |v|²
            if is_grounded(env, v) {
                v.heli.body.maybe_slept();
            }
        }
        if leaf(env, "TOD_Sky.get_IsNight", None, |e, _| e.is_night()) {
            env.set_flags(v, RESERVED6, 0);
        } else {
            env.set_flags(v, 0, RESERVED6);
        }
        engine::check_engine_state(env, v);
        let rate = v.heli.fuel_per_sec;
        engine::tick_fuel(env, v, rate);
        let dt = env.fixed_dt();
        v.heli.body.simulate(dt);
    })
}
