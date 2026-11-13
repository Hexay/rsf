//! A `DiverPropulsionVehicle` node ↔ [`Sub`] (`_steer` as the rudder), and a human-powered `Bike`
//! node's `HumanFuelSystem` and sprint fields.

use rsf_vectors::format::f32_val;
use rsf_vectors::{Node, Vector};
use serde_json::Value;

use super::build::{bool_of, f32_of, i64_of};
use crate::human::Human;
use crate::sub::Sub;

/// `Flag_Stationary`
const RESERVED6: i64 = 0x4000;

pub fn dpv_of(n: &Node) -> Result<Sub, String> {
    let f = |k: &str| f32_of(n, k).ok_or_else(|| format!("{k} not recorded"));
    Ok(Sub {
        throttle: f("_throttle")?,
        up_down: f("_upDown")?,
        rudder: f("_steer")?,
        last_used: f("timeSinceLastUsed")?,
        idle_fuel_per_sec: f("idleFuelPerSec")?,
        max_fuel_per_sec: f("maxFuelPerSec")?,
        auto_surface: f("timeUntilAutoSurface")?,
        ..Default::default()
    })
}

pub fn dpv_fields(s: &Sub) -> Vec<(&'static str, Value)> {
    vec![("_throttle", f32_val(s.throttle)), ("_upDown", f32_val(s.up_down)), ("_steer", f32_val(s.rudder)), ("timeSinceLastUsed", f32_val(s.last_used))]
}

/// `rigidBody.IsSleeping()` is physics: `UpdateMovementState` left `Reserved6` (asleep and
/// unmounted) in `post` (else unchanged from `pre`); only an unmounted body's answer counts.
pub fn asleep(v: &Vector, ent: u64) -> Option<bool> {
    let flags = v.post.node(ent).and_then(|n| i64_of(n, "flags")).or_else(|| i64_of(v.pre.node(ent)?, "flags"))?;
    Some(flags & RESERVED6 != 0)
}

/// `poweredBy == Human`: the `HumanFuelSystem` (`engineController.FuelSystem`), `sprintTime`,
/// `sprintRegenTime`, `SprintPercentRemaining`, `wasWantingSlopeSprint`.
pub fn human_bike(n: &Node, v: &mut crate::Vehicle) -> Result<(), String> {
    if i64_of(n, "poweredBy") != Some(1) {
        return Ok(());
    }
    let f = |k: &str| f32_of(n, k).ok_or_else(|| format!("{k} not recorded"));
    v.fuel.human = Some(Human { vehicle: v.id, percent_food: f("percentFood")?.clamp(0.0, 1.0) });
    v.ride.sprint = Some((f("sprintTime")?, f("sprintRegenTime")?));
    v.ride.sprint_left = f("SprintPercentRemaining")?;
    v.ride.slope_sprint = bool_of(n, "wasWantingSlopeSprint").unwrap_or(false);
    Ok(())
}

/// A pedal bike's fuel system: `HumanFuelSystem.pendingFuel` (the rest of `EntityFuelSystem`'s
/// fields do not exist on it).
pub fn human_fuel(n: &Node) -> Option<crate::fuel::FuelSystem> {
    (i64_of(n, "poweredBy") == Some(1)).then(|| crate::fuel::FuelSystem {
        pending_fuel: f32_of(n, "engineController.FuelSystem.pendingFuel").unwrap_or(0.0),
        ..Default::default()
    })
}
