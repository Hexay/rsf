//! `GrowableEntity` / `PlanterBox` fields by vanilla name (`watch::Field`) that the save doesn't
//! carry: a vector's `pre` sets them on the farm's growable or planter (rsf-farm's
//! `vector::fields` names them alike).

use bevy_ecs::prelude::{Entity, World};
use rsf_farm::cache::TimeCached;
use rsf_farm::model::{Growable, Planter};
use serde_json::Value;

use super::{Farming, net_id};
use crate::probe::{V, inventory};
use crate::vector::fields::UNMODELLED;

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

/// A `TimeCachedValue<float>` field of a growable (and, by the same name, of a planter).
#[derive(Clone, Copy)]
enum Cache {
    Sun,
    ArtLight,
    ArtTemp,
}

impl Cache {
    /// The constructor's `refreshCooldown` / `refreshRandomRange` (`GrowableEntity.CalculateQualities`).
    fn fresh(self) -> TimeCached {
        match self {
            Cache::Sun => TimeCached::new(30.0, 5.0),
            Cache::ArtLight | Cache::ArtTemp => TimeCached::new(60.0, 5.0),
        }
    }

    fn of_growable(self, g: &mut Growable) -> &mut Option<TimeCached> {
        match self {
            Cache::Sun => &mut g.sun,
            Cache::ArtLight => &mut g.art_light,
            Cache::ArtTemp => &mut g.art_temp,
        }
    }

    fn of_planter(self, p: &mut Planter) -> Option<&mut Option<TimeCached>> {
        match self {
            Cache::Sun => Some(&mut p.sun),
            Cache::ArtLight => Some(&mut p.art_light),
            Cache::ArtTemp => None,
        }
    }

    fn get_growable(self, g: &Growable) -> Option<TimeCached> {
        match self {
            Cache::Sun => g.sun,
            Cache::ArtLight => g.art_light,
            Cache::ArtTemp => g.art_temp,
        }
    }

    fn get_planter(self, p: &Planter) -> Option<Option<TimeCached>> {
        match self {
            Cache::Sun => Some(p.sun),
            Cache::ArtLight => Some(p.art_light),
            Cache::ArtTemp => None,
        }
    }
}

/// `e`'s cache; `None` when `e` is no farm entity with that cache.
fn read_cache(w: &World, e: Entity, c: Cache) -> Option<Option<TimeCached>> {
    let id = net_id(w, e)?;
    let fm = &w.get_resource::<Farming>()?.0;
    match fm.growables.get(&id) {
        Some(g) => Some(c.get_growable(g)),
        None => c.get_planter(fm.planters.get(&id)?),
    }
}

/// Null clears the cache (vanilla's record of a null cache nulls every member); else `put` on it, made first.
fn set_cache(w: &mut World, e: Entity, c: Cache, v: &Value, put: impl FnOnce(&mut TimeCached, &Value) -> Result<(), String>) -> Result<(), String> {
    let id = net_id(w, e).ok_or(UNMODELLED)?;
    let mut farm = w.get_resource_mut::<Farming>().ok_or(UNMODELLED)?;
    let fm = &mut farm.0;
    let slot = match fm.growables.get_mut(&id) {
        Some(g) => c.of_growable(g),
        None => fm.planters.get_mut(&id).and_then(|p| c.of_planter(p)).ok_or(UNMODELLED)?,
    };
    if v.is_null() {
        *slot = None;
        return Ok(());
    }
    put(slot.get_or_insert_with(|| c.fresh()), v)
}

fn put_f32(slot: fn(&mut TimeCached) -> &mut f32) -> impl Fn(&mut TimeCached, &Value) -> Result<(), String> {
    move |t, v| {
        *slot(t) = rsf_vectors::format::f32_of(v).ok_or_else(|| format!("can't decode {v}"))?;
        Ok(())
    }
}

fn put_bool(slot: fn(&mut TimeCached) -> &mut bool) -> impl Fn(&mut TimeCached, &Value) -> Result<(), String> {
    move |t, v| {
        *slot(t) = v.as_bool().ok_or_else(|| format!("can't decode {v}"))?;
        Ok(())
    }
}

/// The cache field itself reads null only while it is; a live cache is an object the bind reaches by its
/// member paths (bind/part.rs `H::Part`), so its bare path then answers nothing.
macro_rules! time_cache {
    ($name:literal, $c:expr) => {
        inventory::submit! { crate::watch::Field {
            path: $name,
            read: |w, e| read_cache(w, e, $c).and_then(|s| s.is_none().then_some(V::Null)),
            // only a null fits here; a new cache object arrives through its member paths
            set: Some(|w, e, v| match v.is_null() {
                true => set_cache(w, e, $c, v, |_, _| Ok(())),
                false => Err(UNMODELLED.into()),
            }),
        } }
        inventory::submit! { crate::watch::Field {
            path: concat!($name, ".cachedValue"),
            read: |w, e| read_cache(w, e, $c).map(|s| s.map_or(V::Null, |t| V::F32(t.cached))),
            set: Some(|w, e, v| set_cache(w, e, $c, v, put_f32(|t| &mut t.cached))),
        } }
        inventory::submit! { crate::watch::Field {
            path: concat!($name, ".cooldown"),
            read: |w, e| read_cache(w, e, $c).map(|s| s.map_or(V::Null, |t| V::F32(t.cooldown))),
            set: Some(|w, e, v| set_cache(w, e, $c, v, put_f32(|t| &mut t.cooldown))),
        } }
        inventory::submit! { crate::watch::Field {
            path: concat!($name, ".hasRun"),
            read: |w, e| read_cache(w, e, $c).map(|s| s.map_or(V::Null, |t| V::Bool(t.has_run))),
            set: Some(|w, e, v| set_cache(w, e, $c, v, put_bool(|t| &mut t.has_run))),
        } }
        inventory::submit! { crate::watch::Field {
            path: concat!($name, ".forceNextRun"),
            read: |w, e| read_cache(w, e, $c).map(|s| s.map_or(V::Null, |t| V::Bool(t.force_next_run))),
            set: Some(|w, e, v| set_cache(w, e, $c, v, put_bool(|t| &mut t.force_next_run))),
        } }
    };
}

time_cache!("sunExposure", Cache::Sun);
time_cache!("artificialLightExposure", Cache::ArtLight);
time_cache!("artificialTemperatureExposure", Cache::ArtTemp);
