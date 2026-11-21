//! `TrainSignal`'s fields by vanilla name (watch, the vector bench's pre/post): `lightState`,
//! `prevTargetLightState`, `nextSignal`, `ourSplineDist`.

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::train_signal::{Light, Signal};
use crate::probe::V;

macro_rules! signal_field {
    ($path:literal, $read:expr, $set:expr) => {
        crate::probe::inventory::submit! { crate::watch::Field { path: $path, read: $read, set: Some($set) } }
    };
}

fn light_of(v: &Value) -> Result<Light, String> {
    Ok(match v.as_i64() {
        Some(0) => Light::None,
        Some(1) => Light::Green,
        Some(2) => Light::Yellow,
        Some(3) => Light::Red,
        _ => return Err(format!("not a LightState: {v}")),
    })
}

impl crate::vector::FromValue for Light {
    fn from_value(v: &Value) -> Option<Self> {
        light_of(v).ok()
    }
}

fn edit(w: &mut World, e: Entity, f: impl FnOnce(&mut Signal)) -> Result<(), String> {
    let mut s = w.get_mut::<Signal>(e).ok_or("no TrainSignal track")?;
    f(&mut s);
    Ok(())
}

fn set_light(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let l = light_of(v)?;
    edit(w, e, |s| s.light = l)
}

fn set_prev_target(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let l = light_of(v)?;
    edit(w, e, |s| s.prev_target = l)
}

fn set_next(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let n = crate::vector::net_entity(w, v)?;
    edit(w, e, |s| s.next = n)
}

fn set_dist(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let d = <f32 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("not a float: {v}"))?;
    edit(w, e, |s| s.dist = d)
}

/// `testFX` is an editor toggle, off on every shipped signal; ours has no test-lights path.
fn set_test_fx(_: &mut World, _: Entity, v: &Value) -> Result<(), String> {
    if v.as_bool() == Some(false) { Ok(()) } else { Err(format!("testFX {v}: not modelled")) }
}

fn id(w: &World, e: Option<Entity>) -> V {
    e.and_then(|e| w.get::<crate::entity::Networkable>(e)).map_or(V::Null, |n| V::Id(n.id.0))
}

signal_field!("lightState", |w, e| w.get::<Signal>(e).map(|s| V::Int(s.light as i64)), set_light);
signal_field!("prevTargetLightState", |w, e| w.get::<Signal>(e).map(|s| V::Int(s.prev_target as i64)), set_prev_target);
signal_field!("nextSignal", |w, e| w.get::<Signal>(e).map(|s| id(w, s.next)), set_next);
signal_field!("ourSplineDist", |w, e| w.get::<Signal>(e).map(|s| V::F32(s.dist)), set_dist);
signal_field!("testFX", |w, e| w.get::<Signal>(e).map(|_| V::Bool(false)), set_test_fx);
