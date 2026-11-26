//! A vehicle's `rigidBody.linearVelocity` vector key over its `Track` velocity (`base_vehicle::local_velocity_server`).

use bevy_ecs::prelude::*;

use super::track::Track;
use crate::probe::V;
use crate::vector::FromValue;
use crate::watch::Field;

fn set(w: &mut World, e: Entity, v: &serde_json::Value) -> Result<(), String> {
    let x = rsf_physics::Vec3::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    if !crate::deployable::ctx::is(w, e, "BaseVehicle") {
        return Err("not a BaseVehicle".into());
    }
    let mut en = w.entity_mut(e);
    if !en.contains::<Track>() {
        en.insert(Track::default());
    }
    en.get_mut::<Track>().ok_or("no Track")?.3 = Some(x);
    Ok(())
}

crate::probe::inventory::submit! {
    Field {
        path: "rigidBody.linearVelocity",
        read: |w, e| crate::deployable::ctx::is(w, e, "BaseVehicle").then(|| V::from(super::base_vehicle::local_velocity_server(w, e))),
        set: Some(set),
    }
}
