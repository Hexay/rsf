//! `EntityFuelSystem`: the fuel tank child (slot 0), the cached `HasFuel` check and fractional burn.
//! A pedal bike's `HumanFuelSystem` takes each call instead (`human`).

use serde_json::Value;

use crate::env::{Env, traced};
use crate::human::{self, Human};
use crate::math::{clamp01, floor_to_int};

/// A vehicle's `EntityFuelSystem` (unsaved: a load starts it fresh), or its `HumanFuelSystem`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FuelSystem {
    /// `fuelStorageInstance`: the tank's net id.
    pub tank: Option<u64>,
    pub pending_fuel: f32,
    pub next_fuel_check_time: f32,
    pub cached_has_fuel: bool,
    pub human: Option<Human>,
}

/// port: EntityFuelSystem.GetFuelAmount
pub fn get_fuel_amount(env: &mut dyn Env, fs: &FuelSystem) -> i32 {
    if let Some(h) = fs.human {
        return human::get_fuel_amount(env, h);
    }
    traced(env, "EntityFuelSystem.GetFuelAmount", None, &[], |env| amount(env, fs))
}

fn amount(env: &mut dyn Env, fs: &FuelSystem) -> i32 {
    match fs.tank.and_then(|t| env.fuel_item(t)) {
        Some((n, _)) if n >= 1 => n,
        _ => 0,
    }
}

/// port: EntityFuelSystem.GetFuelFraction
pub fn get_fuel_fraction(env: &mut dyn Env, fs: &FuelSystem) -> f32 {
    if let Some(h) = fs.human {
        return human::get_fuel_fraction(env, h);
    }
    traced(env, "EntityFuelSystem.GetFuelFraction", None, &[], |env| match fs.tank.and_then(|t| env.fuel_item(t)) {
        Some((n, max)) if n >= 1 => clamp01(n as f32 / max as f32),
        _ => 0.0,
    })
}

/// port: EntityFuelSystem.HasFuel — re-checked when `Time.time` passes the cached check, then
/// again 1–2 s later (`Random.Range(1, 2)`, the shared stream).
pub fn has_fuel(env: &mut dyn Env, fs: &mut FuelSystem, force: bool) -> bool {
    if let Some(h) = fs.human {
        return human::has_fuel(env, h, force);
    }
    traced(env, "EntityFuelSystem.HasFuel", None, &[("forceCheck", Value::Bool(force))], |env| {
        let now = env.time();
        if now > fs.next_fuel_check_time || force {
            fs.cached_has_fuel = get_fuel_amount(env, fs) as f32 > 0.0;
            fs.next_fuel_check_time = (now as f64 + env.random_range(1.0, 2.0) as f64) as f32;
        }
        fs.cached_has_fuel
    })
}

/// port: EntityFuelSystem.TryUseFuel — the analytics are not ported.
pub fn try_use_fuel(env: &mut dyn Env, fs: &mut FuelSystem, seconds: f32, per_second: f32) -> i32 {
    if let Some(h) = fs.human {
        return human::try_use_fuel(env, h, &mut fs.pending_fuel, seconds, per_second);
    }
    let args = [("seconds", rsf_vectors::format::f32_val(seconds)), ("fuelUsedPerSecond", rsf_vectors::format::f32_val(per_second))];
    traced(env, "EntityFuelSystem.TryUseFuel", None, &args, |env| {
        let Some(tank) = fs.tank else { return 0 };
        match env.fuel_item(tank) {
            Some((n, _)) if n >= 1 => {}
            _ => return 0,
        }
        fs.pending_fuel = (fs.pending_fuel as f64 + seconds as f64 * per_second as f64) as f32;
        if fs.pending_fuel >= 1.0 {
            let used = floor_to_int(fs.pending_fuel);
            // a use-up's removal (`onItemAddedRemoved` → reset) is deferred past this call
            env.use_item(tank, used);
            fs.pending_fuel -= used as f32;
            return used;
        }
        0
    })
}

/// port: EntityFuelSystem.OnFuelAddedRemoved — the tank's `onItemAddedRemoved`: the next
/// `HasFuel` re-checks (no vehicle passes a callback).
pub fn on_fuel_added_removed(fs: &mut FuelSystem) {
    fs.next_fuel_check_time = 0.0;
}
