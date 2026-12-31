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
    /// `timeSinceLastPush`'s zero time (never pushed: the TimeSince's 0 stamp).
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
    /// TODO(exact): modelled for a helicopter the PhysX scene simulates too.
    pub body: crate::body_sleep::BodySleep,
    pub flight: crate::heli_move::Flight,
    pub impact: Impact,
}

/// `BaseHelicopter`'s crash fields: `pendingImpactDamage`, `nextDamageTime`, `nextEffectTime`, and
/// `BaseVehicle.nextCollisionFXTime`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Impact {
    pub pending: f32,
    pub next_damage: f32,
    pub next_effect: f32,
    pub next_collision_fx: f32,
}

impl Impact {
    /// `ProcessCollision`'s sums for a hit of strength `num` with `transform.up.y` = `upright`; whether its effect plays.
    pub fn take(&mut self, num: f32, upright: f32, now: f32) -> bool {
        self.pending += num.max(0.05);
        if upright < 0.5 {
            self.pending *= 5.0;
        }
        self.next_damage = now + 0.333;
        let effect = now > self.next_effect;
        if effect {
            self.next_effect = now + 0.25;
        }
        effect
    }
}

/// `HotAirBalloon.serviceCeiling`'s default (`GetServiceCeiling`).
const SERVICE_CEILING: f32 = 175.0;

/// One fixed step's sleep inputs of a helicopter body (VehicleFixedUpdate's branches).
#[derive(Debug, Clone, Copy)]
pub struct WakeStep {
    /// Engine On: MovementUpdate runs.
    pub on: bool,
    /// On: `IsGrounded()` (ApplyForceAtWheels' torques).
    pub grounded: bool,
    /// On: `!groundControl || !IsGrounded()` (the hover force is applied).
    pub hover: bool,
    /// Hover: (`up.y`, `position.y`).
    pub lift: Option<(f32, f32)>,
    /// Off: ApplyHandbrake ran (no driver, push > 2 s ago) on the ground.
    pub handbrake_grounded: bool,
    pub dt: f32,
}

/// The body's wake rule for one fixed step, for an engine-run heli and a replay's pinned one alike.
/// MovementUpdate's `AddForce(up × mass × g × num2 × hoverForceScale)` wakes it iff upright past
/// `liftDotMax` and under `avgTerrainHeight + serviceCeiling` (`avgTerrainHeight` ≥ 0: below the
/// ceiling itself is enough); otherwise only throttle lerps or input torques could: not sized.
pub fn wake_step(body: &mut crate::body_sleep::BodySleep, s: WakeStep, lift_dot_max: f32) {
    if s.on {
        if s.grounded {
            body.maybe_woken();
        }
        if s.hover {
            match s.lift {
                Some((up, y)) if up > lift_dot_max && y < SERVICE_CEILING => body.add_force(),
                _ => body.maybe_woken(),
            }
        }
    } else if s.handbrake_grounded {
        // ApplyHandbrake's `Sleep()` follows recent |v|²
        body.maybe_slept();
    }
    body.simulate(s.dt);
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
    /// port: BaseHelicopter.HelicopterInputState.Reset — on `currentInputState`.
    pub fn reset_input(&mut self) {
        rsf_vectors::cover::hit("BaseHelicopter.HelicopterInputState.Reset");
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
        env.heli_wheels(v.id, !v.heli.wheels_asleep);
        crate::base::stationary_scope(env, v, false);
        if env.time() > v.heli.last_player_input_time + 0.5 {
            set_default_input_state(env, v);
        }
        let on = v.flags & crate::flags::ON != 0;
        let mut step = WakeStep { on, grounded: false, hover: false, lift: None, handbrake_grounded: false, dt: env.fixed_dt() };
        if on {
            step.grounded = is_grounded(env, v);
            step.hover = !v.heli.ground_control || !is_grounded(env, v);
            step.lift = if step.hover { env.lift_pose(v.id) } else { None };
            env.heli_movement(&mut v.heli, step.grounded, step.hover);
        } else if !has_driver(env, v.id) && env.time() - v.heli.last_push > 2.0 {
            step.handbrake_grounded = is_grounded(env, v);
            if step.handbrake_grounded {
                env.heli_handbrake(&mut v.heli);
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
        let ldm = v.heli.lift_dot_max;
        wake_step(&mut v.heli.body, step, ldm);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body_sleep::BodySleep;

    fn hover(up: f32, y: f32) -> WakeStep {
        WakeStep { on: true, grounded: false, hover: true, lift: Some((up, y)), handbrake_grounded: false, dt: 0.0625 }
    }

    #[test]
    fn hover_force_wakes_only_upright_under_the_ceiling() {
        let mut b = BodySleep::default();
        wake_step(&mut b, hover(1.0, 100.0), 0.5);
        assert_eq!(b.is_sleeping(), Some(false));
        for (up, y) in [(0.4, 100.0), (1.0, 180.0)] {
            let mut b = BodySleep::default();
            wake_step(&mut b, hover(up, y), 0.5);
            assert_eq!(b.is_sleeping(), None);
        }
    }
}
