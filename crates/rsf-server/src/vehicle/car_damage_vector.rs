//! The car-damage fields vectors read and set (data/vectors/server/hurt): a module's
//! `PropagateDamage`, a car's modules and death state, an engine storage's multiplier.

use bevy_ecs::prelude::*;
use rsf_vehicle::modular_inventory::CarDeath;

use super::car_damage::{is, propagates, set_propagates};
use super::engine::Engine;
use super::engine::car::ModuleEngine;
use crate::probe::V;
use crate::watch::Field;

fn f32_arg(v: &serde_json::Value) -> Result<f32, String> {
    rsf_vectors::format::f32_of(v).ok_or_else(|| format!("not a float: {v}"))
}

fn death(w: &World, e: Entity) -> Option<CarDeath> {
    w.get::<Engine>(e).filter(|_| is(w, e, "ModularCar")).map(|en| en.0.car.death)
}

fn set_death(w: &mut World, e: Entity, f: impl FnOnce(&mut CarDeath)) -> Result<(), String> {
    let mut en = w.get_mut::<Engine>(e).ok_or("no Engine")?;
    f(&mut en.0.car.death);
    Ok(())
}

fn modules(w: &World, car: Entity) -> Option<V> {
    is(w, car, "ModularCar").then(|| V::Json(super::attached_modules::attached_ids(w, car).into()))
}

fn set_modules(w: &mut World, car: Entity, v: &serde_json::Value) -> Result<(), String> {
    let ids: Vec<u64> = v.as_array().ok_or_else(|| format!("not a list: {v}"))?.iter().map(|x| x.as_u64().ok_or_else(|| format!("not a net id: {x}"))).collect::<Result<_, _>>()?;
    super::attached_modules::set_attached(w, car, &ids);
    Ok(())
}

crate::probe::inventory::submit! {
    Field {
        path: "<PropagateDamage>k__BackingField",
        read: |w, e| is(w, e, "BaseVehicleModule").then(|| V::Bool(propagates(e))),
        set: Some(|_, e, v| {
            set_propagates(e, bool_arg(v)?);
            Ok(())
        }),
    }
}

crate::probe::inventory::submit! {
    Field { path: "<AttachedModuleEntities>k__BackingField", read: modules, set: Some(set_modules) }
}

crate::probe::inventory::submit! {
    Field {
        path: "internalDamageMultiplier",
        read: |w, e| {
            let m = super::prefab(w, e).filter(|i| i.is("EngineStorage"))?.fields.base.modular.as_ref().map_or(0.5, |m| m.internal_damage);
            Some(V::F32(m))
        },
        set: None,
    }
}

/// A `VehicleModuleEngine` property backing field over its [`ModuleEngine`] state.
macro_rules! engine_field {
    ($path:literal, $f:ident, $v:ident, $arg:expr) => {
        crate::probe::inventory::submit! {
            Field {
                path: $path,
                read: |w, e| w.get::<ModuleEngine>(e).map(|m| V::$v(m.0.$f)),
                set: Some(|w, e, v| {
                    let x = $arg(v)?;
                    w.get_mut::<ModuleEngine>(e).ok_or("no ModuleEngine")?.0.$f = x;
                    Ok(())
                }),
            }
        }
    };
}

fn bool_arg(v: &serde_json::Value) -> Result<bool, String> {
    v.as_bool().ok_or_else(|| format!("not a bool: {v}"))
}

engine_field!("<IsUsable>k__BackingField", is_usable, Bool, bool_arg);
engine_field!("<PerformanceFractionAcceleration>k__BackingField", perf_acceleration, F32, f32_arg);
engine_field!("<PerformanceFractionTopSpeed>k__BackingField", perf_top_speed, F32, f32_arg);
engine_field!("<PerformanceFractionFuelEconomy>k__BackingField", perf_fuel_economy, F32, f32_arg);
engine_field!("<OverallPerformanceFraction>k__BackingField", perf_overall, F32, f32_arg);

crate::probe::inventory::submit! {
    Field {
        path: "deathDamageCounter",
        read: |w, e| death(w, e).map(|d| V::F32(d.death_damage_counter)),
        set: Some(|w, e, v| {
            let x = f32_arg(v)?;
            set_death(w, e, |d| d.death_damage_counter = x)
        }),
    }
}

crate::probe::inventory::submit! {
    // a TimeSince: the Time.time it was zeroed at
    Field {
        path: "timeSinceDeath",
        read: |w, e| death(w, e).map(|d| V::F32(d.death_time)),
        set: Some(|w, e, v| {
            let x = f32_arg(v)?;
            set_death(w, e, |d| d.death_time = x)
        }),
    }
}
