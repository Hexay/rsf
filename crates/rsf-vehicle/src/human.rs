//! `HumanFuelSystem` (pedal bikes, `Bike.poweredBy == Human`): the driver's calories and
//! hydration are the fuel. `EntityFuelSystem`'s callers dispatch here (`fuel`).

use serde_json::Value;

use crate::env::{Env, traced};
use crate::math::{floor_to_int, round_to_int};

/// The constructor's arguments: the owner and `Mathf.Clamp01(percentFood)`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Human {
    pub vehicle: u64,
    pub percent_food: f32,
}

/// port: HumanFuelSystem.GetFuelAmount — `FloorToInt(calories + hydration)`, 0 without a driver.
pub fn get_fuel_amount(env: &mut dyn Env, h: Human) -> i32 {
    traced(env, "HumanFuelSystem.GetFuelAmount", None, &[], |env| match env.driver_food(h.vehicle) {
        Some([(c, _), (w, _)]) => floor_to_int((f64::from(c) + f64::from(w)) as f32),
        None => 0,
    })
}

/// port: HumanFuelSystem.GetFuelFraction
pub fn get_fuel_fraction(env: &mut dyn Env, h: Human) -> f32 {
    traced(env, "HumanFuelSystem.GetFuelFraction", None, &[], |env| match env.driver_food(h.vehicle) {
        Some([(_, c), (_, w)]) => {
            let pf = f64::from(h.percent_food);
            let food = (f64::from(c) * pf) as f32;
            let water = (f64::from(w) * (1.0 - pf)) as f32;
            (f64::from(food) + f64::from(water)) as f32
        }
        None => 0.0,
    })
}

/// port: HumanFuelSystem.HasFuel — no cache, no draw.
pub fn has_fuel(env: &mut dyn Env, h: Human, force: bool) -> bool {
    traced(env, "HumanFuelSystem.HasFuel", None, &[("forceCheck", Value::Bool(force))], |env| {
        let Some([(_, c), (_, w)]) = env.driver_food(h.vehicle) else { return false };
        if h.percent_food == 0.0 {
            w > 0.0
        } else if h.percent_food == 1.0 {
            c > 0.0
        } else {
            w > 0.0 || c > 0.0
        }
    })
}

/// port: HumanFuelSystem.TryUseFuel — always 0. Gotcha: vanilla adds `seconds +
/// fuelUsedPerSecond` and takes back only the whole points eaten, so once `pendingFuel` passes 1
/// it never falls back: every later tick eats.
pub fn try_use_fuel(env: &mut dyn Env, h: Human, pending: &mut f32, seconds: f32, per_second: f32) -> i32 {
    let args = [("seconds", rsf_vectors::format::f32_val(seconds)), ("fuelUsedPerSecond", rsf_vectors::format::f32_val(per_second))];
    traced(env, "HumanFuelSystem.TryUseFuel", None, &args, |env| {
        if env.driver_food(h.vehicle).is_none() {
            return 0;
        }
        *pending = (f64::from(*pending) + (f64::from(seconds) + f64::from(per_second))) as f32;
        if *pending < 1.0 {
            return 0;
        }
        let pf = f64::from(h.percent_food);
        let (food, water) = ((f64::from(per_second) * pf) as f32, (f64::from(per_second) * (1.0 - pf)) as f32);
        if let Some(eaten) = env.eat_driver_food(h.vehicle, food, water) {
            for (before, after) in eaten {
                *pending = (f64::from(*pending) - f64::from(round_to_int((f64::from(before) - f64::from(after)) as f32))) as f32;
            }
        }
        0
    })
}
