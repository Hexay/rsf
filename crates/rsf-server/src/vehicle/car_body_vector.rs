//! A modular car's `rigidBody.*` vector keys over `Car::body` (rsf-physics `rigid::body`). The raw PhysX keys
//! (`Px*`, tools/tap ProbePx.cs) and Unity's cached mass and mass frame are set; the reads Unity derives from them
//! are held, so every vector checks the native ports. Order and sync caveats: research/vehicles/car-sim.md § Push 4.

use bevy_ecs::prelude::*;
use serde_json::Value;

use rsf_physics::rigid::body::Body;
use rsf_physics::{Quat, Vec3};

use super::engine::Engine;
use crate::probe::V;
use crate::vector::FromValue;
use crate::watch::Field;

/// The body as the probe reads it: synced first (tools/tap ProbePx), so a refresh's moved shapes are re-placed.
fn body(w: &World, e: Entity) -> Option<Body> {
    super::car_sync::synced(w, e).map(|r| r.unwrap_or_else(|why| unimplemented!("{why}")))
}

fn with_body(w: &mut World, e: Entity, put: impl FnOnce(&mut Body)) -> Result<(), String> {
    let mut en = w.get_mut::<Engine>(e).filter(|en| en.0.kind == rsf_vehicle::Kind::ModularCar).ok_or("not a modular car")?;
    // a vector's keys set the whole body: a live-built one (the pre world's spawn) is not its start
    if en.0.car.live_body {
        en.0.car.body = Body::default();
        en.0.car.live_body = false;
    }
    put(&mut en.0.car.body);
    en.0.car.synced_tick = 0;
    Ok(())
}

fn set_body<T: FromValue>(w: &mut World, e: Entity, v: &Value, put: fn(&mut Body, T)) -> Result<(), String> {
    let x = T::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    with_body(w, e, |b| put(b, x))
}

macro_rules! set_field {
    ($path:literal, $t:ty, |$b:ident| $place:expr) => {
        crate::probe::inventory::submit! {
            Field {
                path: $path,
                read: |w, e| body(w, e).map(|$b| V::from($place)),
                set: Some(|w, e, v| set_body::<$t>(w, e, v, |$b, x| $place = x)),
            }
        }
    };
}

macro_rules! held_field {
    ($path:literal, |$b:ident| $read:expr) => {
        crate::probe::inventory::submit! {
            Field { path: $path, read: |w, e| body(w, e).map(|$b| V::from($read)), set: None }
        }
    };
    (unsynced $path:literal, |$b:ident| $read:expr) => {
        crate::probe::inventory::submit! {
            Field { path: $path, read: |w, e| super::car_sync::car_body(w, e).map(|$b| V::from($read)), set: None }
        }
    };
}

set_field!("rigidBody.mass", f32, |b| b.mass);
set_field!("rigidBody.centerOfMass", Vec3, |b| b.cmass.p);
set_field!("rigidBody.inertiaTensorRotation", Quat, |b| b.cmass.q);
set_field!("rigidBody.PxInvMass", f32, |b| b.inv_mass);
set_field!("rigidBody.PxInvInertia", Vec3, |b| b.inv_inertia);
set_field!("rigidBody.PxBody2WorldQ", Quat, |b| b.body2world.q);
set_field!("rigidBody.PxBody2WorldP", Vec3, |b| b.body2world.p);
set_field!("rigidBody.PxLinAcc", Vec3, |b| b.lin_acc);
set_field!("rigidBody.PxAngAcc", Vec3, |b| b.ang_acc);
set_field!("rigidBody.PxLinDv", Vec3, |b| b.lin_dv);
set_field!("rigidBody.PxAngDv", Vec3, |b| b.ang_dv);

fn shape_words(v: &Value) -> Option<Vec<Vec<u32>>> {
    v.as_array()?.iter().map(|s| s.as_array()?.iter().map(|w| u32::from_str_radix(w.as_str()?.strip_prefix("0x")?, 16).ok()).collect()).collect()
}

fn words_value(list: &[Vec<u32>]) -> V {
    let words = |s: &Vec<u32>| Value::Array(s.iter().map(|b| Value::String(format!("0x{b:08x}"))).collect());
    V::Json(Value::Array(list.iter().map(words).collect()))
}

macro_rules! words_field {
    ($path:literal, |$b:ident| $place:expr) => {
        crate::probe::inventory::submit! {
            Field {
                path: $path,
                read: |w, e| body(w, e).map(|$b| words_value(&$place)),
                set: Some(|w, e, v| {
                    let words = shape_words(v).ok_or_else(|| format!("not a shape list: {v}"))?;
                    with_body(w, e, |$b| $place = words.into())
                }),
            }
        }
    };
}

words_field!("rigidBody.PxShapes", |b| b.shapes);
words_field!("rigidBody.PxShapeOwners", |b| b.owners);

held_field!("rigidBody.position", |b| b.global_pose().p);
held_field!("rigidBody.rotation", |b| b.global_pose().q);
held_field!("rigidBody.inertiaTensor", |b| b.inertia());
// the probe calls them with Unity's default step, Time.fixedDeltaTime; they don't sync [inferred: vec-hurt-load#18's
// torque reads the frame before a refresh that followed the call's AddExplosionForce, its Px keys the frame after]
held_field!(unsynced "rigidBody.GetAccumulatedForce()", |b| b.accumulated_force(crate::item_physics::FIXED_DT));
held_field!(unsynced "rigidBody.GetAccumulatedTorque()", |b| b.accumulated_torque(crate::item_physics::FIXED_DT));
