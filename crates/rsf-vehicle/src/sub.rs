//! `BaseSubmarine` (solo, duo): the driver's input, the auto-surface up/down input, oxygen, fuel
//! burn, the light (`Reserved5`) and torpedo-ammo (`Reserved6`) flags. Buoyancy, thrust, the climb
//! and the torpedo launch are physics: the engine answers the depth (`curSubDepthY`), stationary
//! (`Reserved7`) and the torpedo storage.

use crate::engine::{self, EngineState};
use crate::env::{Env, has_driver, is_driver, traced};
use crate::flags::{ON, RESERVED6};
use crate::input::{InputState, button};
use crate::math::clamp;
use crate::sub_drive::SubDrive;
use crate::Vehicle;

pub const RESERVED5: i32 = 0x800;
const RESERVED7: i32 = 0x8000;

/// The inputs, oxygen and the prefab's rates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sub {
    pub throttle: f32,
    /// `_upDown` (the getter is [`up_down_input`]).
    pub up_down: f32,
    pub rudder: f32,
    pub oxygen: f32,
    /// `curSubDepthY`
    pub depth: f32,
    /// `timeSinceLastUsed`'s zero time.
    pub last_used: f32,
    pub primary_fire: bool,
    pub prev_primary_fire: bool,
    pub idle_fuel_per_sec: f32,
    pub max_fuel_per_sec: f32,
    pub auto_surface: f32,
    /// `timeSinceTorpedoFired` / `timeSinceFailRPCSent` zero times, `reloadTime`.
    pub torpedo_fired: f32,
    pub fail_rpc: f32,
    pub reload_time: f32,
    /// `targetClimbSpeed`
    pub climb: f32,
    /// `PhysicalRudderAngle`
    pub rudder_angle: f32,
    /// A DPV's `targetPitch`, `targetRoll`.
    pub pitch: f32,
    pub roll: f32,
}

impl Sub {
    /// port: BaseSubmarine.ServerInit — `timeSinceLastUsed = timeUntilAutoSurface`, full oxygen.
    pub fn new(now: f32, idle_fuel_per_sec: f32, max_fuel_per_sec: f32, auto_surface: f32) -> Self {
        Self { oxygen: 1.0, last_used: now - auto_surface, idle_fuel_per_sec, max_fuel_per_sec, auto_surface, ..Default::default() }
    }
}

fn axis(plus: bool, minus: bool) -> f32 {
    if plus { 1.0 } else if minus { -1.0 } else { 0.0 }
}

/// port: BaseSubmarine.PlayerServerInput — a fresh move press starts an engine that is off.
pub fn player_server_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    traced(env, "BaseSubmarine.PlayerServerInput", Some(v.id), &[], |env| {
        v.sub.last_used = env.time();
        if !is_driver(env, v.id, player) {
            return;
        }
        let s = &mut v.sub;
        s.up_down = axis(input.is_down(button::SPRINT), input.is_down(button::DUCK));
        s.throttle = axis(input.is_down(button::FORWARD), input.is_down(button::BACKWARD));
        s.rudder = if input.is_down(button::LEFT) { -1.0 } else { axis(input.is_down(button::RIGHT), false) };
        s.primary_fire = input.is_down(button::FIRE_PRIMARY);
        let fresh = [button::FORWARD, button::BACKWARD, button::SPRINT, button::DUCK].iter().any(|&b| input.just_pressed(b));
        if engine::state(v) == EngineState::Off && fresh {
            engine::try_start_engine(env, v, player);
        }
    })
}

/// port: BaseSubmarine.GetUpDownInput — at `now`: auto-surface past `timeUntilAutoSurface` unused;
/// no diving with the engine not on.
pub fn up_down_input(v: &Vehicle, now: f32) -> f32 {
    if now - v.sub.last_used >= v.sub.auto_surface {
        0.15
    } else if engine::state(v) != EngineState::On {
        v.sub.up_down.max(0.0)
    } else {
        v.sub.up_down
    }
}

/// port: BaseSubmarine.MeetsEngineRequirements
pub fn meets_engine_requirements(env: &mut dyn Env, v: &Vehicle) -> bool {
    traced(env, "BaseSubmarine.MeetsEngineRequirements", Some(v.id), &[], |env| env.any_mounted(v.id))
}

/// port: BaseSubmarine.OnEngineStartFailed
pub fn on_engine_start_failed(env: &mut dyn Env, v: &Vehicle) {
    traced(env, "BaseSubmarine.OnEngineStartFailed", Some(v.id), &[], |env| env.client_rpc(v.id, "EngineStartFailed", None))
}

/// port: BaseSubmarine.ServerFlagsChanged — the lights come on with the engine.
pub fn on_flags_changed(env: &mut dyn Env, v: &mut Vehicle, old: i32, next: i32) {
    traced(env, "BaseSubmarine.ServerFlagsChanged", Some(v.id), &[], |env| {
        if next & ON != 0 && old & ON == 0 {
            env.set_flags(v, RESERVED5, 0);
        }
    })
}

/// port: BaseSubmarine.VehicleFixedUpdate — past BaseVehicle's `Reserved7`, nothing while
/// stationary and off; oxygen, the engine check and burn, the torpedo-ammo flag, the lights off
/// 300 s unused. The body's forces are `Env::sub_forces`; the drag and collision damage are the engine's.
pub fn fixed_update(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "BaseSubmarine.VehicleFixedUpdate", Some(v.id), &[], |env| {
        crate::base::stationary_scope(env, v, true);
        if v.flags & RESERVED7 != 0 && v.flags & ON == 0 {
            v.sub.climb = 0.0;
            return;
        }
        let dt = env.fixed_dt();
        // `wasOnSurface` only feeds achievements
        v.sub.depth = env.sub_depth(v.id);
        let surfaced = v.sub.depth < 1.1;
        // the drag pick (physics), and `GetDriver() == null` below
        let driven = has_driver(env, v.id);
        let s = &mut v.sub;
        if surfaced {
            s.oxygen = if s.oxygen < 0.5 { 0.5 } else { clamp(s.oxygen + dt / 40.0, 0.0, 1.0) };
        } else if env.any_mounted(v.id) {
            s.oxygen = clamp(s.oxygen - dt / (OXYGEN_MINUTES * 60.0 * 2.0), 0.0, 1.0);
        }
        engine::check_engine_state(env, v);
        if engine::state(v) == EngineState::On {
            let per_second = crate::math::lerp(v.sub.idle_fuel_per_sec, v.sub.max_fuel_per_sec, v.sub.throttle.abs());
            engine::tick_fuel(env, v, per_second);
        }
        let mut drive = SubDrive {
            throttle: if engine::state(v) == EngineState::On { v.sub.throttle } else { 0.0 },
            rudder: v.sub.rudder,
            up_down: up_down_input(v, env.time()),
            speed: 0.0,
            depth: v.sub.depth,
            on: v.flags & ON != 0,
        };
        if drive.on && drive.in_water() {
            drive.speed = crate::env::get_speed(env, "BaseSubmarine.GetSpeed", v.id);
        }
        env.sub_forces(&mut v.sub, &drive, v.flags & RESERVED7 == 0 || drive.on);
        let mut want = Vec::with_capacity(2);
        if let Some(ammo) = env.torpedo_ammo(v.id) {
            want.push((RESERVED6, ammo));
        }
        match env.driver(v.id).filter(|_| driven) {
            Some(d) if v.sub.primary_fire => fire_torpedo(env, v, d),
            Some(_) => {}
            None => v.sub.primary_fire = false,
        }
        v.sub.prev_primary_fire = v.sub.primary_fire;
        if env.time() - v.sub.last_used > 300.0 && v.flags & RESERVED5 != 0 {
            want.push((RESERVED5, false));
        }
        let (on, off) = crate::boat::split(&want);
        if on | off != 0 {
            env.set_flags(v, on, off);
        }
    })
}

/// `VehicleFixedUpdate`'s fire: in the water (`curSubDepthY` > 0.2) and reloaded, a driver in a safe
/// zone only resets the reload; else `TryFireProjectile` (the launch is the engine's) at
/// `GetSpeed() + 2` minimum speed, `TorpedoFired` on a launch. A fresh press that launched nothing
/// tells the driver `TorpedoFireFailed` (at most every 0.5 s).
fn fire_torpedo(env: &mut dyn Env, v: &mut Vehicle, driver: u64) {
    let now = env.time();
    let mut failed = true;
    if v.sub.depth > 0.2 && now - v.sub.torpedo_fired >= v.sub.reload_time {
        if traced(env, "BasePlayer.InSafeZone", Some(driver), &[], |env| env.in_safe_zone(driver)) {
            v.sub.torpedo_fired = now;
        } else {
            let speed = crate::env::get_speed(env, "BaseSubmarine.GetSpeed", v.id);
            let min_speed = (f64::from(speed) + 2.0) as f32;
            let args = [("minSpeed", rsf_vectors::format::f32_val(min_speed))];
            let fired = traced(env, "BaseMountable.TryFireProjectile", Some(v.id), &args, |env| env.fire_torpedo(v.id, driver, min_speed));
            if fired {
                v.sub.torpedo_fired = now;
                failed = false;
                env.mark_hostile(driver);
                env.client_rpc(v.id, "TorpedoFired", None);
            }
        }
    }
    if !v.sub.prev_primary_fire && failed && now - v.sub.fail_rpc > 0.5 {
        v.sub.fail_rpc = now;
        env.client_rpc_player(v.id, "TorpedoFireFailed", driver);
    }
}

/// port: BaseSubmarine.LightToggle — the driver's.
pub fn light_toggle(env: &mut dyn Env, v: &mut Vehicle, player: u64) {
    traced(env, "BaseSubmarine.LightToggle", Some(v.id), &[], |env| {
        if !is_driver(env, v.id, player) {
            return;
        }
        let old = v.flags;
        let (on, off) = if old & RESERVED5 != 0 { (0, RESERVED5) } else { (RESERVED5, 0) };
        env.flags_scope(v, old, on, off);
    })
}

/// `BaseSubmarine.oxygenminutes` (convar default).
pub const OXYGEN_MINUTES: f32 = 10.0;
