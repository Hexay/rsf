//! `DiverPropulsionVehicle` (a `BaseMountable`, ridden on itself): the rider's input, engine
//! requirements, `UpdateMovementState` (`Reserved6`), the fuel burn and its `CL_SetFuel`, the light.
//! Its inputs live in [`crate::sub::Sub`] (`rudder` = `_steer`), its forces in [`crate::dpv_drive`].

use crate::dpv_drive::DpvDrive;
use crate::engine::{self, EngineState};
use crate::env::{Env, traced};
use crate::input::{InputState, button};
use crate::math::{lerp, round_to_int};
use crate::sub::{self, RESERVED5};
use crate::flags::ON;
use crate::{Vehicle, fuel};

/// `Flag_Stationary`
const RESERVED6: i32 = 0x4000;

fn axis(plus: bool, minus: bool) -> f32 {
    if plus { 1.0 } else if minus { -1.0 } else { 0.0 }
}

/// port: DiverPropulsionVehicle.PlayerServerInput — a fresh FORWARD or BACKWARD press starts an
/// engine that is off.
pub fn player_server_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    traced(env, "DiverPropulsionVehicle.PlayerServerInput", Some(v.id), &[], |env| {
        let s = &mut v.sub;
        s.last_used = env.time();
        s.throttle = axis(input.is_down(button::FORWARD), input.is_down(button::BACKWARD));
        s.rudder = if input.is_down(button::LEFT) { -1.0 } else if input.is_down(button::RIGHT) { 1.0 } else { 0.0 };
        s.up_down = axis(input.is_down(button::SPRINT), input.is_down(button::DUCK));
        if engine::state(v) == EngineState::Off && (input.just_pressed(button::FORWARD) || input.just_pressed(button::BACKWARD)) {
            engine::try_start_engine(env, v, player);
        }
    })
}

/// `ThrottleInput`: 0 unless the engine is on.
pub fn throttle_input(v: &Vehicle) -> f32 {
    if engine::state(v) == EngineState::On { v.sub.throttle } else { 0.0 }
}

/// port: DiverPropulsionVehicle.MeetsEngineRequirements — `AnyMounted()`.
pub fn meets_engine_requirements(env: &mut dyn Env, v: &Vehicle) -> bool {
    traced(env, "DiverPropulsionVehicle.MeetsEngineRequirements", Some(v.id), &[], |env| env.any_mounted(v.id))
}

/// port: DiverPropulsionVehicle.OnEngineStartFailed
pub fn on_engine_start_failed(env: &mut dyn Env, v: &Vehicle) {
    traced(env, "DiverPropulsionVehicle.OnEngineStartFailed", Some(v.id), &[], |env| env.client_rpc(v.id, "CL_EngineStartFailed", None))
}

/// port: DiverPropulsionVehicle.LightToggle — any rider, no checks.
pub fn light_toggle(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "DiverPropulsionVehicle.LightToggle", Some(v.id), &[], |env| {
        if v.flags & RESERVED5 != 0 { env.set_flags(v, 0, RESERVED5) } else { env.set_flags(v, RESERVED5, 0) }
    })
}

/// port: DiverPropulsionVehicle.SendClientFuelInfo — `CL_SetFuel(ushort amount, byte ticks)`, ticks =
/// `RoundToInt(GetFuelFraction() × 12)`.
pub fn send_client_fuel_info(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "DiverPropulsionVehicle.SendClientFuelInfo", Some(v.id), &[], |env| {
        let ticks = round_to_int((f64::from(fuel::get_fuel_fraction(env, &v.fuel)) * 12.0) as f32) as u8;
        let amount = fuel::get_fuel_amount(env, &v.fuel) as u16;
        env.client_rpc_fuel(v.id, amount, ticks);
    })
}

/// port: DiverPropulsionVehicle.DPVDecay() — `BaseBoat.WaterVehicleDecay(this, 60, timeSinceLastUsed,
/// BaseSubmarine.outsidedecayminutes, deepwaterdecayminutes, MotorRowboat.decaystartdelayminutes, true)`.
pub fn dpv_decay(outside_minutes: f32, deep_water_minutes: f32, start_delay_minutes: f32, water_vehicle_decay: impl FnOnce(f32, f32, f32, f32, bool)) {
    water_vehicle_decay(60.0, outside_minutes, deep_water_minutes, start_delay_minutes, true);
}

/// port: DiverPropulsionVehicle.SetFuelUpdateInventoryCallback(StorageContainer) — the tank's
/// `onItemAddedRemoved` gains `SendClientFuelInfo`.
pub fn set_fuel_update_inventory_callback(env: &mut dyn crate::inventory::InventoryEnv, container: u64, dpv: u64) {
    env.add_item_added_removed(container, dpv, "DiverPropulsionVehicle.SendClientFuelInfo");
}

/// port: DiverPropulsionVehicle.VehicleFixedUpdate — `UpdateMovementState` (`Reserved6` = asleep and
/// unmounted), nothing more while stationary, `CheckEngineState`, the burn `Lerp(idle, max,
/// |throttle|)` (a whole unit used → `SendClientFuelInfo`), then on a body in water the forces, or in too
/// shallow water its rider off. TODO(exact): BaseMountable's boundary repel.
pub fn fixed_update(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "DiverPropulsionVehicle.VehicleFixedUpdate", Some(v.id), &[], |env| {
        let stationary = env.body_asleep(v.id) && !env.any_mounted(v.id);
        if stationary { env.set_flags(v, RESERVED6, 0) } else { env.set_flags(v, 0, RESERVED6) }
        if v.flags & RESERVED6 != 0 {
            return;
        }
        let mounted = env.any_mounted(v.id);
        let water = env.dpv_water_and_drag(mounted);
        engine::check_engine_state(env, v);
        if engine::state(v) == EngineState::On {
            let rate = lerp(v.sub.idle_fuel_per_sec, v.sub.max_fuel_per_sec, throttle_input(v).abs());
            if engine::tick_fuel(env, v, rate) > 0 {
                send_client_fuel_info(env, v);
            }
        }
        let Some(water) = water else { return };
        v.sub.depth = water.over;
        // `IsInWater`
        if water.over <= 0.1 {
            return;
        }
        if !water.deep_enough {
            env.dismount_all_players(v.id);
            return;
        }
        let drive = DpvDrive { throttle: throttle_input(v), steer: v.sub.rudder, up_down: sub::up_down_input(v, env.time()), on: v.flags & ON != 0 };
        env.dpv_forces(&mut v.sub, &drive);
    })
}
