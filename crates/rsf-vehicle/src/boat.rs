//! `MotorRowboat` (rowboat, RHIB) and `HotAirBalloon`: the driver's input, the per-fixed-step
//! flags and the fuel burn (a balloon's inflation: `balloon::inflate`). Buoyancy, drag, thrust (`Env::boat_forces`) and
//! the balloon's lift are the engine's; `Reserved7` (stationary) and `Reserved9` (submerged) come from it (`Env`).

use crate::env::{Env, is_driver, traced};
use crate::flags::{ON, RESERVED6};
use crate::fuel;
use crate::input::{InputState, button};
use crate::math::{clamp, inverse_lerp, move_towards};
use crate::{Kind, Vehicle};

const RESERVED2: i32 = 0x100;
const RESERVED3: i32 = 0x200;
const RESERVED4: i32 = 0x400;
const RESERVED7: i32 = 0x8000;
const RESERVED8: i32 = 0x1_0000;
const RESERVED9: i32 = 0x2_0000;
const RESERVED12: i32 = 0x20_0000;

/// A boat's unsaved steering state (`BaseBoat`), or a balloon's fuel rate.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Boat {
    pub steering: f32,
    pub gas_pedal: f32,
    /// RHIB: `targetGasPedal`.
    pub target_gas: f32,
    /// `lastHadDriverTime` (unsaved: 0 after a spawn or load).
    pub last_had_driver: f32,
    /// `fuelPerSec`
    pub fuel_per_sec: f32,
    /// `timeSinceLastUsedFuel`'s zero time (`BoatDecay`'s gate: rsf-server `engine::boat_decay`).
    pub last_used_fuel: f32,
    /// A `Tugboat` (a MotorRowboat with its own fuel RPC, lights and horn).
    pub tug: bool,
    /// RHIB: `centerOfMass` is lowered (`Server_Release`, for 3 s).
    pub com_lowered: bool,
    /// `pidController`, made at its first use.
    pub pid: Option<crate::pid::PidQuat>,
}

/// `Tugboat.LightsAreOn` / `Flag_Horn`
const RESERVED5: i32 = 0x800;
const RESERVED18: i32 = 0x4000_0000;

fn axis(input: &InputState, plus: i32, plus_v: f32, minus: i32, minus_v: f32) -> f32 {
    if input.is_down(plus) {
        plus_v
    } else if input.is_down(minus) {
        minus_v
    } else {
        0.0
    }
}

fn is_rhib(v: &Vehicle) -> bool {
    v.kind == Kind::Rhib
}

/// port: BaseBoat.PlayerServerInput → MotorRowboat.DriverInput (BaseBoat's, then the heartbeat) /
/// RHIB.DriverInput (its target gas pedal and steering after the base's).
pub fn player_server_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    traced(env, "MotorRowboat.PlayerServerInput", Some(v.id), &[], |env| {
        if !is_driver(env, v.id, player) {
            return;
        }
        let b = &mut v.boat;
        b.gas_pedal = axis(input, button::FORWARD, 1.0, button::BACKWARD, -0.5);
        b.steering = axis(input, button::LEFT, 1.0, button::RIGHT, -1.0);
        b.last_had_driver = env.time();
        if is_rhib(v) {
            v.boat.target_gas = v.boat.gas_pedal;
        }
        // port: Tugboat.DriverInput — the horn follows FIRE_PRIMARY
        let horn = input.is_down(button::FIRE_PRIMARY);
        if v.boat.tug && horn != (v.flags & RESERVED18 != 0) {
            apply(env, v, &[(RESERVED18, horn)]);
        }
    })
}

/// port: Tugboat.LightToggle — the driver's; off while the engine is.
pub fn tug_light_toggle(env: &mut dyn Env, v: &mut Vehicle, player: u64) {
    traced(env, "Tugboat.LightToggle", Some(v.id), &[], |env| {
        if is_driver(env, v.id, player) {
            let on = engine_on(v) && v.flags & RESERVED5 == 0;
            apply(env, v, &[(RESERVED5, on)]);
        }
    })
}

/// port: Tugboat.VehicleFixedUpdate — `SetFuelAmount(int)` when the base's step changed the
/// amount, then the lights go off with the engine.
fn tug_fixed_update(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "Tugboat.VehicleFixedUpdate", Some(v.id), &[], |env| {
        let before = fuel::get_fuel_amount(env, &v.fuel);
        rowboat_fixed_update(env, v);
        let after = fuel::get_fuel_amount(env, &v.fuel);
        if after != before {
            env.client_rpc_i32(v.id, "SetFuelAmount", after);
        }
        if v.flags & RESERVED5 != 0 && !engine_on(v) {
            apply(env, v, &[(RESERVED5, false)]);
        }
    })
}

/// port: MotorRowboat.DisableTransferProtection — a driven boat that is on drops its inputs and
/// restamps `lastHadDriverTime`; the caller runs the base's after.
/// TODO(exact): no caller (ours has no Nexus transfers); a check needs a transfer-protected boat
/// (a Nexus arrival) dumped before and after.
pub fn disable_transfer_protection(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "MotorRowboat.DisableTransferProtection", Some(v.id), &[], |env| {
        if crate::env::has_driver(env, v.id) && v.flags & ON != 0 {
            (v.boat.gas_pedal, v.boat.steering) = (0.0, 0.0);
            v.boat.last_had_driver = env.time();
        }
    })
}

/// The owner's `EngineOn` (virtual).
fn engine_on(v: &Vehicle) -> bool {
    if v.kind == Kind::Rhib { rhib_engine_on(v) } else { motor_rowboat_engine_on(v) }
}

/// port: MotorRowboat.EngineOn
fn motor_rowboat_engine_on(v: &Vehicle) -> bool {
    rsf_vectors::cover::hit("MotorRowboat.EngineOn");
    v.flags & ON != 0
}

/// port: RHIB.EngineOn — MotorRowboat's.
fn rhib_engine_on(v: &Vehicle) -> bool {
    rsf_vectors::cover::hit("RHIB.EngineOn");
    motor_rowboat_engine_on(v)
}

/// port: MotorRowboat.EngineOnEligible (BaseBoat's: on, not flipped, alive; then fuel and a driver
/// within 75 s).
pub fn engine_on_eligible(env: &mut dyn Env, v: &mut Vehicle) -> bool {
    let id = v.id;
    traced(env, "MotorRowboat.EngineOnEligible", Some(id), &[], |env| {
        if !(engine_on(v) && !is_flipped(env, id) && !v.dead) {
            return false;
        }
        fuel::has_fuel(env, &mut v.fuel, false) && env.time() - v.boat.last_had_driver < 75.0
    })
}

/// `BaseVehicle.IsFlipped` (the body's pose).
pub(crate) fn is_flipped(env: &mut dyn Env, id: u64) -> bool {
    traced(env, "BaseVehicle.IsFlipped", Some(id), &[], |env| crate::base::is_flipped(env.up_y(id)))
}

/// port: MotorRowboat.SetFlags — one scope (one `EntityFlags` message); `Set` writes at once, so
/// `EngineOn()` past `Set(On, …)` reads the new `On`.
fn set_flags(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "MotorRowboat.SetFlags", Some(v.id), &[], |env| {
        let on = engine_on_eligible(env, v);
        let b = v.boat;
        let mut want = vec![
            (RESERVED3, b.steering > 0.0),
            (RESERVED4, b.steering < 0.0),
            (ON, on),
            (RESERVED2, on && b.gas_pedal != 0.0),
            (RESERVED12, on && b.gas_pedal < 0.0),
        ];
        if let Some(s) = env.boat_submerged(v.id) {
            want.push((RESERVED9, s));
        }
        want.push((RESERVED6, fuel::has_fuel(env, &mut v.fuel, false)));
        want.push((RESERVED8, env.recently_pushed(v.id)));
        let (on, off) = split(&want);
        env.set_flags_only(v, on, off);
    })
}

pub(crate) fn split(want: &[(i32, bool)]) -> (i32, i32) {
    let (mut on, mut off) = (0, 0);
    for &(f, set) in want {
        if set { on |= f } else { off |= f }
    }
    (on, off)
}

fn apply(env: &mut dyn Env, v: &mut Vehicle, want: &[(i32, bool)]) {
    let (on, off) = split(want);
    env.set_flags(v, on, off);
}

/// port: MotorRowboat.DriverHeartbeat
pub fn driver_heartbeat(env: &mut dyn Env, v: &mut Vehicle) {
    v.boat.last_had_driver = env.time();
}

/// BoatAI.OnTick's `if (!Boat.IsOn()) StartEngine(Boat)`.
pub fn ai_start_engine(env: &mut dyn Env, v: &mut Vehicle) {
    if !engine_on(v) {
        engine_toggle(env, v, true);
    }
}

/// BoatAI.StopEngine
pub fn ai_stop_engine(env: &mut dyn Env, v: &mut Vehicle) {
    if engine_on(v) {
        engine_toggle(env, v, false);
    }
}

/// port: MotorRowboat.EngineToggle — `On` as wanted if a forced `HasFuel` passes, then the
/// body's wake-up.
pub fn engine_toggle(env: &mut dyn Env, v: &mut Vehicle, wants_on: bool) {
    traced(env, "MotorRowboat.EngineToggle", Some(v.id), &[("wantsOn", serde_json::Value::Bool(wants_on))], |env| {
        use crate::engine::EngineHook;
        if fuel::has_fuel(env, &mut v.fuel, true) {
            if wants_on && env.engine_hook(EngineHook::Start, v.id, None) {
                return;
            }
            apply(env, v, &[(ON, wants_on)]);
            if wants_on {
                env.wake_boat(v.id);
                env.engine_hook(EngineHook::Started, v.id, None);
            }
        }
    })
}

/// port: MotorRowboat.VehicleFixedUpdate (RHIB's gas pedal easing first, then BaseBoat's input
/// reset, the flipped boat's `DismountAllPlayers`) — the steering drift without a driver, `SetFlags`,
/// the fuel burn while on. Transfer protection is not ported.
/// port: RHIB.VehicleFixedUpdate()
pub fn fixed_update(env: &mut dyn Env, v: &mut Vehicle) {
    if v.boat.tug {
        return tug_fixed_update(env, v);
    }
    if !is_rhib(v) {
        return rowboat_fixed_update(env, v);
    }
    traced(env, "RHIB.VehicleFixedUpdate", Some(v.id), &[], |env| {
        v.boat.gas_pedal = move_towards(v.boat.gas_pedal, v.boat.target_gas, env.fixed_dt());
        rowboat_fixed_update(env, v);
    })
}

/// `MotorRowboat.VehicleFixedUpdate` itself (a RHIB's base call).
pub fn rowboat_fixed_update(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "MotorRowboat.VehicleFixedUpdate", Some(v.id), &[], |env| {
        let dt = env.fixed_dt();
        // BaseBoat.VehicleFixedUpdate: no input while the engine is off
        if !engine_on(v) {
            (v.boat.gas_pedal, v.boat.steering) = (0.0, 0.0);
        }
        // BaseVehicle.VehicleFixedUpdate's own scope
        if let Some(s) = env.stationary(v.id) {
            apply(env, v, &[(RESERVED7, s)]);
        }
        // BaseBoat.VehicleFixedUpdate's tail
        let on = engine_on(v);
        env.boat_forces(&mut v.boat, on, v.dead);
        if env.any_mounted(v.id) && is_flipped(env, v.id) {
            env.dismount_all_players(v.id);
        }
        let since = env.time() - v.boat.last_had_driver;
        if since > 15.0 {
            v.boat.steering += inverse_lerp(15.0, 30.0, since);
            // Gotcha: vanilla's arguments are swapped (`Clamp(-1, 1, steering)`): always 1 here.
            v.boat.steering = clamp(-1.0, 1.0, v.boat.steering);
            if since > 75.0 {
                v.boat.gas_pedal = 0.0;
            }
        }
        set_flags(env, v);
        if engine_on(v) {
            let k = if v.flags & RESERVED2 != 0 { 1.0 } else { 0.0333 };
            fuel::try_use_fuel(env, &mut v.fuel, dt * k, v.boat.fuel_per_sec);
            v.boat.last_used_fuel = env.time();
        }
    })
}

/// port: HotAirBalloon.FixedUpdate — the engine stops without fuel or when waterlogged, burns
/// while on (`IsOn` before the scope applies), `Reserved6` = fuel, `Reserved7` = grounded,
/// `Reserved8` = `CanModifyEquipment`.
pub fn balloon_fixed_update(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "HotAirBalloon.FixedUpdate", Some(v.id), &[], |env| {
        let mut want = Vec::with_capacity(2);
        if !fuel::has_fuel(env, &mut v.fuel, false) || traced(env, "WaterLevel.Test", None, &[], |env| env.water_test(v.id)) {
            want.push((ON, false));
        }
        // FlagsUpdateScope.Set writes owner.flags at once: the On cleared above already stops this burn
        let on = engine_on(v) && want.is_empty();
        if on {
            let dt = env.fixed_dt();
            fuel::try_use_fuel(env, &mut v.fuel, dt, v.boat.fuel_per_sec);
        }
        want.push((RESERVED6, fuel::has_fuel(env, &mut v.fuel, false)));
        let state = env.balloon_state(v.id);
        if let Some((grounded, modify)) = state {
            want.extend([(RESERVED7, grounded), (RESERVED8, modify)]);
        }
        let (rise, awake) = env.balloon_motion(v.id);
        v.balloon.crushing = (v.balloon.fully_inflated() && rise < 0.0) || (rise > 0.0 && rise < 0.75);
        let inflated = crate::balloon::inflate(env, v, on, state.map(|s| s.0), &mut want);
        v.balloon.folded = !awake && v.balloon.inflation <= 0.0;
        apply(env, v, &want);
        if inflated {
            env.send_network_update(v.id);
        }
        env.balloon_forces(&mut v.balloon, on);
    })
}
