//! `MiningQuarry` fields by vanilla name (`watch::Field`): the prefab's constants, and
//! `pendingWork`, which a vector's `pre` sets.

use bevy_ecs::prelude::{Entity, World};

use super::{Quarry, fields};
use crate::probe::{V, inventory};
use crate::truth::quarry::QuarryFields;

fn constant(w: &World, e: Entity, f: fn(&QuarryFields) -> V) -> Option<V> {
    w.get::<Quarry>(e)?;
    fields(w, e).as_ref().map(f)
}

fn set_pending(w: &mut World, e: Entity, v: &serde_json::Value) -> Result<(), String> {
    let f = rsf_vectors::format::f32_of(v).ok_or("not a float")?;
    w.get_mut::<Quarry>(e).ok_or("no Quarry")?.pending_work = f;
    Ok(())
}

macro_rules! quarry_field {
    ($path:literal, $read:expr, $set:expr) => {
        inventory::submit! { crate::watch::Field { path: $path, read: $read, set: $set } }
    };
}

quarry_field!("pendingWork", |w, e| w.get::<Quarry>(e).map(|q| V::F32(q.pending_work)), Some(set_pending));
quarry_field!("canExtractLiquid", |w, e| constant(w, e, |f| V::Bool(f.can_extract_liquid)), None);
quarry_field!("canExtractSolid", |w, e| constant(w, e, |f| V::Bool(f.can_extract_solid)), None);
quarry_field!("processRate", |w, e| constant(w, e, |f| V::F32(f.process_rate)), None);
quarry_field!("workPerFuel", |w, e| constant(w, e, |f| V::F32(f.work_per_fuel)), None);
quarry_field!("workToAdd", |w, e| constant(w, e, |f| V::F32(f.work_to_add)), None);
