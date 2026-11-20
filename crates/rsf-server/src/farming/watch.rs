//! `GrowableEntity` fields by vanilla name (`watch::Field`) that the save doesn't carry: a vector's
//! `pre` sets them on the farm's growable.

use bevy_ecs::prelude::{Entity, World};
use rsf_farm::model::Growable;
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

macro_rules! growable_field {
    ($path:literal, $read:expr, $set:expr) => {
        inventory::submit! { crate::watch::Field { path: $path, read: $read, set: Some($set) } }
    };
}

growable_field!("seasons", |w, e| read(w, e, |g| V::Int(g.seasons.into())), |w, e, v| {
    set(w, e, v, |v| v.as_i64().and_then(|i| i32::try_from(i).ok()), |g, x| g.seasons = x)
});
growable_field!("underWater", |w, e| read(w, e, |g| V::Bool(g.under_water)), |w, e, v| {
    set(w, e, v, Value::as_bool, |g, x| g.under_water = x)
});
growable_field!("terrainTypeValue", |w, e| read(w, e, |g| V::F32(g.terrain_type_value)), |w, e, v| {
    set(w, e, v, rsf_vectors::format::f32_of, |g, x| g.terrain_type_value = x)
});
