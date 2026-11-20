//! `MetalDetectorSource` fields and convars by vanilla name (`watch::Field`/`Static`): the
//! prefab's constants, and the radius and spots a vector's `pre` sets.

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use super::{ATTEMPTS, MAX_SOURCES, MIN_DISTANCE, MIN_SOURCES, MetalDetectorSource, RADIUS, RADIUS_BUFFER, TIMEOUT};
use crate::math::Vec3;
use crate::probe::{V, inventory};
use crate::truth::Prefabs;

fn is_source(w: &World, e: Entity) -> bool {
    let prefab = w.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id);
    prefab.is_some_and(|p| w.resource::<Prefabs>().get(p).is_some_and(|i| i.is("MetalDetectorSource")))
}

fn constant(w: &World, e: Entity, v: V) -> Option<V> {
    is_source(w, e).then_some(v)
}

fn source(w: &mut World, e: Entity) -> Result<bevy_ecs::world::Mut<'_, MetalDetectorSource>, String> {
    if !is_source(w, e) {
        return Err("not a MetalDetectorSource".into());
    }
    if w.get::<MetalDetectorSource>(e).is_none() {
        w.entity_mut(e).insert(MetalDetectorSource::default());
    }
    w.get_mut::<MetalDetectorSource>(e).ok_or_else(|| "no MetalDetectorSource".into())
}

fn read_radius(w: &World, e: Entity) -> Option<V> {
    is_source(w, e).then(|| V::F32(w.get::<MetalDetectorSource>(e).map_or(0.0, |s| s.radius)))
}

fn set_radius(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let f = rsf_vectors::format::f32_of(v).ok_or("not a float")?;
    source(w, e)?.radius = f;
    Ok(())
}

fn read_locations(w: &World, e: Entity) -> Option<V> {
    if !is_source(w, e) {
        return None;
    }
    let spots = w.get::<MetalDetectorSource>(e).map(|s| s.locations.clone()).unwrap_or_default();
    Some(V::Json(Value::Array(spots.iter().map(|p| V::Floats(vec![p.x, p.y, p.z]).json()).collect())))
}

fn set_locations(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let spots = v.as_array().ok_or("not a list")?;
    let spots = spots
        .iter()
        .map(|p| {
            let c: Option<Vec<f32>> = p.as_array()?.iter().map(rsf_vectors::format::f32_of).collect();
            c.filter(|c| c.len() == 3).map(|c| Vec3::new(c[0], c[1], c[2]))
        })
        .collect::<Option<Vec<_>>>()
        .ok_or("not a list of Vector3")?;
    source(w, e)?.locations = spots;
    Ok(())
}

macro_rules! field {
    ($path:literal, $read:expr, $set:expr) => {
        inventory::submit! { crate::watch::Field { path: $path, read: $read, set: $set } }
    };
}

macro_rules! convar {
    ($path:literal, $v:expr) => {
        inventory::submit! { crate::watch::Static { path: $path, read: |_| $v, set: None } }
    };
}

field!("<SpawnRadius>k__BackingField", read_radius, Some(set_radius));
field!("<SpawnLocations>k__BackingField", read_locations, Some(set_locations));
field!("SpawnRadiusMin", |w, e| constant(w, e, V::F32(RADIUS.0)), None);
field!("SpawnRadiusMax", |w, e| constant(w, e, V::F32(RADIUS.1)), None);
field!("SpawnRadiusBuffer", |w, e| constant(w, e, V::F32(RADIUS_BUFFER)), None);
field!("MinSources", |w, e| constant(w, e, V::Int(MIN_SOURCES.into())), None);
field!("MaxSources", |w, e| constant(w, e, V::Int(MAX_SOURCES.into())), None);
convar!("MetalDetectorSource.TimeoutDuration", V::F32(TIMEOUT));
convar!("MetalDetectorSource.AttemptsPerSubSourceSpawn", V::Int(ATTEMPTS.into()));
convar!("MetalDetectorSource.MinDistanceBetweenSubSources", V::F32(MIN_DISTANCE));
