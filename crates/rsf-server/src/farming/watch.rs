//! `GrowableEntity` / `PlanterBox` fields by vanilla name (`watch::Field`) that the save doesn't
//! carry: a vector's `pre` sets them on the farm's growable or planter (rsf-farm's
//! `vector::fields` names them alike). A null time cache needs no field: unregistered reads null.

use bevy_ecs::prelude::{Entity, World};
use rsf_farm::model::{Growable, Planter};
use serde_json::Value;

use super::{Farming, net_id};
use crate::probe::{V, inventory};

fn read(w: &World, e: Entity, f: fn(&Growable) -> V) -> Option<V> {
    w.get_resource::<Farming>()?.0.growables.get(&net_id(w, e)?).map(f)
}

fn set<T>(w: &mut World, e: Entity, v: &Value, parse: fn(&Value) -> Option<T>, f: fn(&mut Growable, T)) -> Result<(), String> {
    let x = parse(v).ok_or_else(|| format!("can't decode {v}"))?;
    let id = net_id(w, e).ok_or("no net id")?;
    let mut farm = w.get_resource_mut::<Farming>().ok_or("no Farming")?;
    f(farm.0.growables.get_mut(&id).ok_or("not a farm growable")?, x);
    Ok(())
}

fn read_planter(w: &World, e: Entity, f: fn(&Planter) -> V) -> Option<V> {
    w.get_resource::<Farming>()?.0.planters.get(&net_id(w, e)?).map(f)
}

fn set_planter(w: &mut World, e: Entity, v: &Value, f: fn(&mut Planter, i32)) -> Result<(), String> {
    let x = v.as_i64().and_then(|i| i32::try_from(i).ok()).ok_or_else(|| format!("can't decode {v}"))?;
    edit_planter(w, e, |p| f(p, x))
}

fn edit_planter(w: &mut World, e: Entity, f: impl FnOnce(&mut Planter)) -> Result<(), String> {
    let id = net_id(w, e).ok_or("no net id")?;
    let mut farm = w.get_resource_mut::<Farming>().ok_or("no Farming")?;
    f(farm.0.planters.get_mut(&id).ok_or("not a farm planter")?);
    Ok(())
}

macro_rules! growable_field {
    ($path:literal, $read:expr, $set:expr) => {
        inventory::submit! { crate::watch::Field { path: $path, read: $read, set: Some($set) } }
    };
}

growable_field!("soilSaturation", |w, e| read_planter(w, e, |p| V::Int(p.soil_saturation.into())), |w, e, v| {
    set_planter(w, e, v, |p, x| p.soil_saturation = x)
});
growable_field!("soilSaturationMax", |w, e| read_planter(w, e, |p| V::Int(p.soil_saturation_max.into())), |w, e, v| {
    set_planter(w, e, v, |p, x| p.soil_saturation_max = x)
});
// field: PlanterBox.lastRainCheck (a TimeSince: the vector carries its stamp, as rsf-farm's `vector::fields`)
growable_field!("lastRainCheck", |w, e| read_planter(w, e, |p| V::F32(p.last_rain_check)), |w, e, v| {
    let x = rsf_vectors::format::f32_of(v).ok_or_else(|| format!("can't decode {v}"))?;
    edit_planter(w, e, |p| p.last_rain_check = x)
});
growable_field!("stageAge", |w, e| read(w, e, |g| V::F32(g.stage_age)), |w, e, v| {
    set(w, e, v, rsf_vectors::format::f32_of, |g, x| g.stage_age = x)
});
growable_field!("yieldPool", |w, e| read(w, e, |g| V::F32(g.yield_pool)), |w, e, v| {
    set(w, e, v, rsf_vectors::format::f32_of, |g, x| g.yield_pool = x)
});
growable_field!("planter", |w, e| read(w, e, |g| g.planter.map_or(V::Null, V::Id)), |w, e, v| {
    set(w, e, v, |v| Some(v.as_u64()), |g, x| g.planter = x)
});

growable_field!("seasons", |w, e| read(w, e, |g| V::Int(g.seasons.into())), |w, e, v| {
    set(w, e, v, |v| v.as_i64().and_then(|i| i32::try_from(i).ok()), |g, x| g.seasons = x)
});
growable_field!("underWater", |w, e| read(w, e, |g| V::Bool(g.under_water)), |w, e, v| {
    set(w, e, v, Value::as_bool, |g, x| g.under_water = x)
});
growable_field!("terrainTypeValue", |w, e| read(w, e, |g| V::F32(g.terrain_type_value)), |w, e, v| {
    set(w, e, v, rsf_vectors::format::f32_of, |g, x| g.terrain_type_value = x)
});
