//! `Buoyancy`'s fields of a held body by vanilla's names, for vectors and the one-step check (docs/server/PHYSX.md).

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::buoyancy_defs::Buoyancy;
use super::{PhysxBody, Scene, buoyancy_defs};
use crate::probe::V;
use crate::vector::FromValue;
use crate::watch::Field;

const UNHELD: &str = "no Buoyancy of ours";

fn state(w: &World, e: Entity) -> Option<&Buoyancy> {
    w.get_non_send::<Scene>()?.buoyancy.get(&e)
}

/// Each point's `waveFrequency`.
pub fn wave_frequencies(w: &World, e: Entity) -> Option<Vec<f32>> {
    Some(buoyancy_defs::of(w, e)?.points.iter().map(|p| p.wave_frequency).collect())
}

fn decoded<T: FromValue>(v: &Value) -> Result<T, String> {
    T::from_value(v).ok_or_else(|| format!("can't decode {v}"))
}

fn write<T>(w: &mut World, e: Entity, to: T, put: fn(&mut Buoyancy, T)) -> Result<(), String> {
    let mut s = w.get_non_send_mut::<Scene>().ok_or(UNHELD)?;
    put(s.buoyancy.get_mut(&e).ok_or(UNHELD)?, to);
    Ok(())
}

fn each<T: FromValue>(v: &Value) -> Result<Vec<T>, String> {
    v.as_array().ok_or_else(|| format!("not a list: {v}"))?.iter().map(decoded).collect()
}

fn listed<T: Copy + Into<V>>(all: &[T]) -> V {
    V::Json(Value::Array(all.iter().map(|&x| x.into().json()).collect()))
}

fn damped(w: &mut World, e: Entity, change: impl Fn((f32, f32)) -> (f32, f32)) -> Result<(), String> {
    let Some(&PhysxBody::Live { id, .. }) = w.get::<PhysxBody>(e) else { return Err(UNHELD.into()) };
    let (linear, angular) = change(state(w, e).ok_or(UNHELD)?.damping);
    let mut s = w.get_non_send_mut::<Scene>().ok_or(UNHELD)?;
    buoyancy_defs::set_damping(&mut s, e, id, linear, angular);
    Ok(())
}

macro_rules! fields {
    ($($path:literal, $read:expr, $set:expr;)*) => {
        $(crate::probe::inventory::submit! { Field { path: $path, read: $read, set: Some($set) } })*
    };
}

fields! {
    "buoyancy.submergedFraction", |w, e| Some(V::F32(state(w, e)?.submerged)), |w, e, v| write(w, e, decoded(v)?, |b, x| b.submerged = x);
    "buoyancy.buoyancyScale", |w, e| Some(V::F32(state(w, e)?.scale)), |w, e, v| write(w, e, decoded(v)?, |b, x| b.scale = x);
    "buoyancy.timeInWater", |w, e| Some(V::F32(state(w, e)?.time_in_water)), |w, e, v| write(w, e, decoded(v)?, |b, x| b.time_in_water = x);
    "buoyancy.<timeOutOfWater>k__BackingField", |w, e| Some(V::F32(state(w, e)?.time_out_of_water)), |w, e, v| write(w, e, decoded(v)?, |b, x| b.time_out_of_water = x);
    "buoyancy.points.*.randomOffset", |w, e| Some(listed(&state(w, e)?.random_offset)), |w, e, v| write(w, e, each(v)?, |b, x| b.random_offset = x);
    "buoyancy.points.*.wasSubmergedLastFrame", |w, e| Some(listed(&state(w, e)?.was_submerged)), |w, e, v| write(w, e, each(v)?, |b, x| b.was_submerged = x);
    "rigidBody.linearDamping", |w, e| Some(V::F32(state(w, e)?.damping.0)), |w, e, v| { let x = decoded(v)?; damped(w, e, |d| (x, d.1)) };
    "rigidBody.angularDamping", |w, e| Some(V::F32(state(w, e)?.damping.1)), |w, e, v| { let x = decoded(v)?; damped(w, e, |d| (d.0, x)) };
    "buoyancy.enabled", |w, e| { state(w, e)?; Some(V::Bool(!w.get_non_send::<Scene>()?.buoyancy_off.contains(&e))) }, |w, e, v| {
        let on: bool = decoded(v)?;
        let mut s = w.get_non_send_mut::<Scene>().ok_or(UNHELD)?;
        if on { s.buoyancy_off.remove(&e) } else { s.buoyancy_off.insert(e) };
        Ok(())
    };
    // `Buoyancy.Priority`: High 0, Low 1
    "buoyancy.<BuoyancyPriority>k__BackingField", |w, e| { state(w, e)?; Some(V::Int(w.get_non_send::<Scene>()?.low_priority.contains(&e).into())) }, |w, e, v| {
        let low = decoded::<i32>(v)? == 1;
        let mut s = w.get_non_send_mut::<Scene>().ok_or(UNHELD)?;
        if low { s.low_priority.insert(e) } else { s.low_priority.remove(&e) };
        Ok(())
    };
}
