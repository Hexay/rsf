//! `BaseVehicle.VehicleFixedUpdate`'s part every family runs first (through `base.` calls).

use crate::Vehicle;
use crate::env::{Env, traced};

pub const RESERVED7: i32 = 0x8000;

/// port: BaseVehicle.IsFlipped — `up_y` = `Dot(Vector3.up, transform.up)` (exactly `up.y`).
pub fn is_flipped(up_y: f32) -> bool {
    up_y <= 0.175
}

/// port: BaseVehicle.VehicleFixedUpdate — the `Reserved7` scope (`DetermineIfStationary`: the body
/// asleep and nobody mounted; the engine's answer, `None` keeps the flag). The seat clipping check
/// and `OnServerWake` are physics. `traced`: the family's probes record `DetermineIfStationary`.
pub fn stationary_scope(env: &mut dyn Env, v: &mut Vehicle, traced_call: bool) {
    let s = if traced_call {
        traced(env, "BaseVehicle.DetermineIfStationary", Some(v.id), &[], |env| env.stationary(v.id))
    } else {
        env.stationary(v.id)
    };
    set_stationary(env, v, s);
}

/// `stationary_scope` with ModularCar's `DetermineIfStationary` (the body's pose unchanged since the last step).
pub fn car_stationary_scope(env: &mut dyn Env, v: &mut Vehicle) {
    match env.body_pose(v.id) {
        Some(pose) => {
            let s = crate::ground_parts::car_determine_if_stationary(pose, &mut v.car.prev_pose);
            set_stationary(env, v, Some(s));
        }
        None => stationary_scope(env, v, false),
    }
}

fn set_stationary(env: &mut dyn Env, v: &mut Vehicle, s: Option<bool>) {
    if let Some(s) = s {
        let (on, off) = if s { (RESERVED7, 0) } else { (0, RESERVED7) };
        env.set_flags(v, on, off);
    }
}
