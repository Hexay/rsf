//! A delivery drone's unsaved fields and its FixedUpdate for the vector bench (docs/net/PROBES.md § Vectors). The physics
//! step is not part of a call, so its pushes are read where vanilla's probe reads them: the body's accumulators.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::rigid::body::Body;
use rsf_physics::rigid::closest::Pose;
use serde_json::json;

use super::drone_motors::Input;
use super::drone_state::DeliveryFlight;
use super::drone_step;
use crate::entity::bounds::{position, rotation_of};
use crate::item_physics::FIXED_DT;
use crate::probe::V;
use crate::vector::{Cx, FromProbe, FromValue, Json, Vector};
use crate::watch::Field;

/// [`drone_step::fixed_update`] on the free body, standing where the drone does.
pub fn fixed_update(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let (p, q) = (position(world, e).ok_or("no pose")?, rotation_of(world, e));
    with_body(world, e, |b| b.set_global_pose(Pose { p, q }))?;
    let mut body = change(world, e, |f| f.body.take())?.ok_or("no body")?;
    drone_step::fixed_update(world, e, &mut *body);
    change(world, e, |f| f.body = Some(body))?;
    Ok(None)
}

fn change<T>(w: &mut World, e: Entity, put: impl FnOnce(&mut DeliveryFlight) -> T) -> Result<T, String> {
    w.get_mut::<DeliveryFlight>(e).map(|mut f| put(&mut f)).ok_or_else(|| "not a delivery drone".to_owned())
}

fn with_body(w: &mut World, e: Entity, put: impl FnOnce(&mut Body)) -> Result<(), String> {
    if w.get::<DeliveryFlight>(e).is_some_and(|f| f.body.is_none()) {
        let built = drone_step::build(w, e);
        change(w, e, |f| f.body = built)?;
    }
    change(w, e, |f| f.body.as_mut().map(|b| put(b.rigid_mut())))?.ok_or_else(|| "no Rigidbody".to_owned())
}

fn value<T: FromValue>(v: &Json) -> Result<T, String> {
    T::from_value(v).ok_or_else(|| format!("can't decode {v}"))
}

fn input_of(v: &Json) -> Result<Input, String> {
    let part = |k: &str| v.get(k).ok_or_else(|| format!("no {k} in {v}"));
    Ok(Input { movement: value(part("movement")?)?, throttle: value(part("throttle")?)?, yaw: value(part("yaw")?)? })
}

fn bits(f: f32) -> Json {
    json!(format!("0x{:08x}", f.to_bits()))
}

/// `pitch` is only a pilot's.
fn input_json(i: &Input) -> Json {
    let m = i.movement;
    json!({"movement": [bits(m.x), bits(m.y), bits(m.z)], "throttle": bits(i.throttle), "pitch": bits(0.0), "yaw": bits(i.yaw)})
}

macro_rules! flight_field {
    ($path:literal, |$f:ident| $read:expr, |$g:ident, $v:ident| $put:expr) => {
        crate::probe::inventory::submit! {
            Field {
                path: $path,
                read: |w, e| w.get::<DeliveryFlight>(e).map(|$f| $read),
                set: Some(|w, e, $v| change(w, e, |$g| { $put; Ok(()) })?),
            }
        }
    };
}

macro_rules! body_field {
    ($path:literal, |$b:ident| $read:expr $(, $place:ident)?) => {
        crate::probe::inventory::submit! {
            Field {
                path: $path,
                read: |w, e| w.get::<DeliveryFlight>(e)?.body.as_ref().map(|f| { let $b = f.rigid(); V::from($read) }),
                set: body_field!(@set $($place)?),
            }
        }
    };
    (@set) => { None };
    (@set $place:ident) => {
        Some(|w, e, v| {
            let x: Vec3 = value(v)?;
            with_body(w, e, |b| b.$place = x)
        })
    };
}

flight_field!("targetPosition", |f| f.target.map_or(V::Null, V::from), |f, v| f.target = if v.is_null() { None } else { Some(value(v)?) });
flight_field!("currentInput", |f| V::Json(input_json(&f.input)), |f, v| f.input = input_of(v)?);
flight_field!("avgTerrainHeight", |f| V::from(f.avg_terrain_height), |f, v| f.avg_terrain_height = value(v)?);
flight_field!("isGrounded", |f| V::from(f.grounded), |f, v| f.grounded = value(v)?);
flight_field!("_goToY", |f| f.go_to_y.map_or(V::Null, V::from), |f, v| f.go_to_y = if v.is_null() { None } else { Some(value(v)?) });
flight_field!("_minimumYLock", |f| f.minimum_y_lock.map_or(V::Null, V::from), |f, v| f.minimum_y_lock = if v.is_null() { None } else { Some(value(v)?) });
flight_field!("_stateGoalPosition", |f| f.state_goal.map_or(V::Null, V::from), |f, v| f.state_goal = if v.is_null() { None } else { Some(value(v)?) });
flight_field!("_sinceLastStateChange", |f| V::from(f.state_change), |f, v| f.state_change = value(v)?);
flight_field!("_sinceLastObstacleBlock", |f| V::from(f.obstacle_block), |f, v| f.obstacle_block = value(v)?);
flight_field!("lastInputTime", |f| V::from(f.last_input), |f, v| f.last_input = value(v)?);
flight_field!("_pickUpTicks", |f| V::from(f.pick_up_ticks), |f, v| f.pick_up_ticks = value(v)?);
body_field!("body.linearVelocity", |b| b.lin_vel, lin_vel);
body_field!("body.angularVelocity", |b| b.ang_vel, ang_vel);
body_field!("body.GetAccumulatedForce()", |b| b.accumulated_force(FIXED_DT));
body_field!("body.GetAccumulatedTorque()", |b| b.accumulated_torque(FIXED_DT));
body_field!("body.inertiaTensor", |b| b.inertia());
