//! `CompleteTrain` of one car (a workcart: no couplings) as `TrainCar.VehicleFixedUpdate` ticks it:
//! the sleep gate, `ParamsTick`'s forces and mass, `MovementTick`'s speed integration and damping.
//! The spline move, the collision triggers, the unloader check and the bodies' sleep are the
//! engine's ([`Env`]). Not modelled: shunting, cinematic driving, other cars' forces and masses.

use crate::env::{Env, traced};
use crate::flags::ON;
use crate::train::get_throttle_force;
use crate::train_collide::EndState;
use crate::Vehicle;

/// `TrainCar.TRAINCAR_MAX_SPEED`
pub const TRAINCAR_MAX_SPEED: f32 = 25.0;

/// PhysX puts a kinematic body (every train car's) to sleep after two steps without a move, not by its `sleepThreshold`
/// (train-drive-v1: moved in its first step, `Reserved7` set by the fourth's `DetermineIfStationary`).
const KINEMATIC_SLEEP_STEPS: u8 = 2;

/// The train's shared state.
#[derive(Debug, Clone, PartialEq)]
pub struct CompleteTrain {
    pub track_speed: f32,
    pub prev_track_speed: f32,
    pub last_moving_time: f32,
    pub total_forces: f32,
    pub total_mass: f32,
    pub ran_update_tick: bool,
    pub lined_up: i32,
    /// The bodies asleep, where the engine has no answer: `SleepAll`ed or at rest for [`KINEMATIC_SLEEP_STEPS`].
    pub asleep: bool,
    /// Update ticks since the last that changed the car's pose (`Env::train_move` zeroes it).
    pub still: u8,
    pub track: OnTrack,
}

/// Where the car stands on the line and what its two ends touch.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OnTrack {
    /// `staticCollidingAtFront` / `Rear` with their monitored contents.
    pub front: EndState,
    pub rear: EndState,
    /// `frontAtEndOfLine` / `rearAtEndOfLine`
    pub front_at_end: bool,
    pub rear_at_end: bool,
    /// `RearTrackSection`
    pub rear_section: Option<usize>,
    /// `distFrontToBackWheel`
    pub front_to_back: f32,
    /// A physics step has run since the car came: its triggers have contents.
    pub stepped: bool,
}

impl Default for CompleteTrain {
    /// `LinedUpToUnload` starts at -1 (none); a train that never moved sleeps in its first tick.
    fn default() -> Self {
        Self { track_speed: 0.0, prev_track_speed: 0.0, last_moving_time: f32::MIN, total_forces: 0.0, total_mass: 0.0, ran_update_tick: false, lined_up: -1, asleep: false, still: 0, track: OnTrack::default() }
    }
}

fn engines_on(v: &Vehicle) -> bool {
    v.flags & ON != 0
}

fn colliding(env: &mut dyn Env, v: &Vehicle) -> bool {
    traced(env, "CompleteTrain.HasAnyCollisions", None, &[], |env| env.train_colliding(v.id))
}

/// port: CompleteTrain.UpdateTick (reset by `PostVehicleFixedUpdate`: [`reset_update_tick`]).
pub fn update_tick(env: &mut dyn Env, v: &mut Vehicle, dt: f32) {
    if v.train.ct.ran_update_tick {
        return;
    }
    v.train.ct.ran_update_tick = true;
    v.train.ct.still = v.train.ct.still.saturating_add(1);
    if let Some(s) = env.pinned_track_speed(v.id) {
        v.train.ct.prev_track_speed = v.train.ct.track_speed;
        v.train.ct.track_speed = s;
        return;
    }
    let asleep = traced(env, "CompleteTrain.IsAllAsleep", None, &[], |env| env.train_asleep(v.id).unwrap_or(v.train.ct.asleep));
    if asleep && !engines_on(v) && !colliding(env, v) {
        v.train.ct.track_speed = 0.0;
        return;
    }
    params_tick(env, v);
    movement_tick(env, v, dt);
    v.train.ct.lined_up = traced(env, "CompleteTrain.CheckLinedUpToUnload", None, &[], |env| env.train_lined_up(v.id));
    let now = env.time();
    let ct = &mut v.train.ct;
    ct.asleep = ct.still >= KINEMATIC_SLEEP_STEPS || (ct.asleep && ct.still > 0);
    if ct.track_speed.abs() > 0.1 {
        ct.last_moving_time = now;
    }
    if !engines_on(v) && !colliding(env, v) && f64::from(now) > f64::from(v.train.ct.last_moving_time) + 10.0 {
        v.train.ct.track_speed = 0.0;
        v.train.ct.asleep = true;
    }
}

/// port: CompleteTrain.ResetUpdateTick
pub fn reset_update_tick(v: &mut Vehicle) {
    v.train.ct.ran_update_tick = false;
}

/// port: TrainCar.PostVehicleFixedUpdate() — `base` is `BaseVehicle.PostVehicleFixedUpdate`.
pub fn post_vehicle_fixed_update(v: &mut Vehicle, base: impl FnOnce(&mut Vehicle)) {
    base(v);
    reset_update_tick(v);
}

/// port: CompleteTrain.ParamsTick — one car: its forces, its whole mass.
fn params_tick(env: &mut dyn Env, v: &mut Vehicle) {
    rsf_vectors::cover::hit("CompleteTrain.ParamsTick");
    let forces = get_forces(env, v);
    v.train.ct.total_forces = forces;
    v.train.ct.total_mass = v.train.mass;
}

/// port: TrainCar.GetForces — the slope's share of gravity plus the engine's force.
pub fn get_forces(env: &mut dyn Env, v: &Vehicle) -> f32 {
    let mut pitch = env.pitch(v.id);
    if pitch > 180.0 {
        pitch = (f64::from(pitch) - 360.0) as f32;
    }
    let slope = f64::from(pitch) / 90.0 * (0.0 - f64::from(GRAVITY_Y)) * f64::from(v.train.mass) * f64::from(0.33f32);
    (0.0 + slope + f64::from(get_throttle_force(v))) as f32
}

/// `Physics.gravity.y`
const GRAVITY_Y: f32 = -9.81;

/// port: CompleteTrain.MovementTick — neither cinematic nor shunting; a lone engine is never an
/// unloadable car, so the unloader's extra damping does not apply.
fn movement_tick(env: &mut dyn Env, v: &mut Vehicle, dt: f32) {
    let ct = &mut v.train.ct;
    ct.prev_track_speed = ct.track_speed;
    let (dt64, damp) = (f64::from(dt), f64::from(v.train.damping));
    ct.track_speed = (f64::from(ct.track_speed) + f64::from(ct.total_forces) * dt64 / f64::from(ct.total_mass)) as f32;
    if ct.track_speed > 0.0 {
        ct.track_speed = (f64::from(ct.track_speed) - damp * 4.0 * dt64) as f32;
        if ct.track_speed < 0.0 {
            ct.track_speed = 0.0;
        }
    } else if ct.track_speed < 0.0 {
        ct.track_speed = (f64::from(ct.track_speed) + damp * 4.0 * dt64) as f32;
        if ct.track_speed > 0.0 {
            ct.track_speed = 0.0;
        }
    }
    let (speed, mass) = (ct.track_speed, ct.total_mass);
    let f = rsf_vectors::format::f32_val;
    let args = [("trackSpeed", f(speed)), ("totalMass", f(mass)), ("deltaTime", f(dt))];
    let s = traced(env, "CompleteTrain.ApplyCollisionsToTrackSpeed", None, &args, |env| env.train_collisions(v, speed));
    let ct = &mut v.train.ct;
    ct.track_speed = crate::math::clamp(s, -(TRAINCAR_MAX_SPEED - 1.0), TRAINCAR_MAX_SPEED - 1.0);
    if ct.track_speed == 0.0 && ct.total_forces == 0.0 {
        return;
    }
    let sel = v.train.track_selection;
    let args = [("trackSelection", serde_json::Value::from(sel)), ("dt", f(dt))];
    traced(env, "TrainCar.FrontTrainCarTick", Some(v.id), &args, |env| env.train_move(v, sel, dt));
}
