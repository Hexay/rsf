//! A `TrainEngine` node ↔ [`Train`]: driver state, prefab fields, the body's mass and damping, its
//! `CompleteTrain`; the train leaves' answers from the vector.

use rsf_vectors::format::f32_val;
use rsf_vectors::{Node, Vector};
use serde_json::Value;

use super::build::{bool_of, f32_of, i64_of};
use crate::complete_train::CompleteTrain;
use crate::train::Train;

const CT: &str = "completeTrain.";
const SYNCS: [&str; 3] = ["__sync_FuelAmountSync", "__sync_NumConnectedCarsSync", "__sync_LinedUpToUnloadSync"];

pub fn train_of(n: &Node) -> Result<Train, String> {
    let f = |k: &str| f32_of(n, k).ok_or_else(|| format!("{k} not recorded"));
    let i = |k: &str| i64_of(n, k).map(|x| x as i32).ok_or_else(|| format!("{k} not recorded"));
    Ok(Train {
        throttle: i("CurThrottleSetting")?,
        button_hold: f("buttonHoldTime")?,
        track_selection: i("localTrackSelection")?,
        idle_fuel_per_sec: f("idleFuelPerSec")?,
        max_fuel_per_sec: f("maxFuelPerSec")?,
        engine_force: f("engineForce")?,
        max_speed: f("maxSpeed")?,
        slowed_max_vel: f("engineSlowedMaxVel")?,
        health_fraction: f("healthFraction")?,
        mass: f("rigidBody.mass")?,
        damping: f("rigidBody.linearDamping")?,
        ct: CompleteTrain {
            track_speed: f(&format!("{CT}trackSpeed"))?,
            prev_track_speed: f(&format!("{CT}prevTrackSpeed"))?,
            last_moving_time: f(&format!("{CT}lastMovingTime"))?,
            total_forces: f(&format!("{CT}TotalForces"))?,
            total_mass: f(&format!("{CT}TotalMass"))?,
            ran_update_tick: bool_of(n, &format!("{CT}ranUpdateTick")).ok_or("ranUpdateTick not recorded")?,
            lined_up: i(&format!("{CT}LinedUpToUnload"))?,
            asleep: false,
            still: 0,
            track: Default::default(),
        },
        syncs: [i(SYNCS[0])?, i(SYNCS[1])?, i(SYNCS[2])?],
    })
}

pub fn train_fields(t: &Train) -> Vec<(&'static str, Value)> {
    let mut out = vec![
        ("CurThrottleSetting", Value::from(t.throttle)),
        ("buttonHoldTime", f32_val(t.button_hold)),
        ("localTrackSelection", Value::from(t.track_selection)),
        ("completeTrain.trackSpeed", f32_val(t.ct.track_speed)),
        ("completeTrain.prevTrackSpeed", f32_val(t.ct.prev_track_speed)),
        ("completeTrain.lastMovingTime", f32_val(t.ct.last_moving_time)),
        ("completeTrain.TotalForces", f32_val(t.ct.total_forces)),
        ("completeTrain.TotalMass", f32_val(t.ct.total_mass)),
        ("completeTrain.ranUpdateTick", Value::Bool(t.ct.ran_update_tick)),
        ("completeTrain.LinedUpToUnload", Value::from(t.ct.lined_up)),
    ];
    out.extend(SYNCS.iter().zip(t.syncs).map(|(k, x)| (*k, Value::from(x))));
    out
}

/// The pose the spline walk (`FrontTrainCarTick`, physics) left: vanilla's own `post`.
pub fn pose(v: &Vector, ent: u64) -> Option<(&'static str, Value)> {
    let k = "transform.localEulerAngles";
    Some((k, v.post.node(ent)?.v.get(k)?.clone()))
}

/// `transform.localEulerAngles.x` before the call.
pub fn pitch(v: &Vector, ent: u64) -> Option<f32> {
    v.pre.node(ent)?.v.get("transform.localEulerAngles")?.as_array()?.first().and_then(rsf_vectors::format::f32_of)
}
