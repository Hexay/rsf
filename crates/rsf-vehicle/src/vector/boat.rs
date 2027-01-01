//! A boat node (`MotorRowboat`, `RHIB`) ↔ [`Boat`]: its steering state and fuel rate.

use rsf_vectors::{Node, Vector};
use rsf_vectors::format::f32_val;
use serde_json::Value;

use super::build::f32_of;
use crate::boat::Boat;

const STEERING: &str = "steering";
const GAS: &str = "gasPedal";
const TARGET_GAS: &str = "targetGasPedal";
const LAST_DRIVER: &str = "lastHadDriverTime";
const LAST_FUEL: &str = "timeSinceLastUsedFuel";

pub fn boat_of(n: &Node) -> Result<Boat, String> {
    let f = |k: &str| f32_of(n, k).ok_or_else(|| format!("{k} not recorded"));
    Ok(Boat {
        steering: f(STEERING)?,
        gas_pedal: f(GAS)?,
        target_gas: f32_of(n, TARGET_GAS).unwrap_or(0.0),
        last_had_driver: f(LAST_DRIVER)?,
        fuel_per_sec: f("fuelPerSec")?,
        last_used_fuel: f32_of(n, LAST_FUEL).unwrap_or(0.0),
        tug: false,
        com_lowered: false,
        pid: None,
    })
}

fn node(v: &Vector, ent: u64) -> Option<&Node> {
    v.pre.node(ent)
}

/// `MotorRowboat.DetermineIfStationary`: `GetLocalVelocity().sqrMagnitude < 0.5 && !AnyMounted()`
/// (an unparented boat's local velocity is its body's).
pub fn stationary(v: &Vector, ent: u64) -> Option<bool> {
    let n = node(v, ent)?;
    let vel: Vec<f64> = n.v.get("rigidBody.linearVelocity")?.as_array()?.iter().filter_map(f32_of_value).map(f64::from).collect();
    let sqr = vel.iter().map(|x| x * x).sum::<f64>() as f32;
    Some(sqr < 0.5 && !any_mounted(v, ent)?)
}

/// `AnyMounted()`: BaseVehicle's `InUse` flag, BaseMountable's (a DPV: no mount points) `Busy`;
/// without recorded flags, a seat (`mountPoints.*.mountable`) with a `_mounted` player.
pub fn any_mounted(v: &Vector, ent: u64) -> Option<bool> {
    const BUSY: i64 = 0x2000;
    const IN_USE: i64 = 0x10_0000;
    let n = node(v, ent)?;
    let seats = n.v.get("mountPoints.*.mountable").and_then(Value::as_array);
    if let Some(f) = n.v.get("flags").and_then(Value::as_i64) {
        let bit = if seats.is_some() { IN_USE } else { BUSY };
        return Some(f & bit != 0);
    }
    let Some(seats) = seats else {
        return Some(n.v.get("_mounted")?.as_u64().is_some_and(|p| p != 0));
    };
    Some(seats.iter().filter_map(Value::as_u64).filter_map(|s| node(v, s)).any(|s| s.v.get("_mounted").and_then(Value::as_u64).is_some_and(|p| p != 0)))
}

/// `buoyancy.submergedFraction > 0.85`
pub fn submerged(v: &Vector, ent: u64) -> Option<bool> {
    Some(f32_of(node(v, ent)?, "buoyancy.submergedFraction")? > 0.85)
}

/// `RecentlyPushed`: `timeSinceLastPush` (its zero time) under 1 s ago.
pub fn recently_pushed(v: &Vector, ent: u64, now: f32) -> Option<bool> {
    Some(((f64::from(now) - f64::from(f32_of(node(v, ent)?, "timeSinceLastPush")?)) as f32) < 1.0)
}

fn f32_of_value(x: &Value) -> Option<f32> {
    rsf_vectors::format::f32_of(x)
}

pub fn boat_fields(b: &Boat) -> Vec<(&'static str, Value)> {
    vec![
        (STEERING, f32_val(b.steering)),
        (GAS, f32_val(b.gas_pedal)),
        (TARGET_GAS, f32_val(b.target_gas)),
        (LAST_DRIVER, f32_val(b.last_had_driver)),
        (LAST_FUEL, f32_val(b.last_used_fuel)),
    ]
}
