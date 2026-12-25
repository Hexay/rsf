//! A vehicle's `rigidBody.linearVelocity` vector key, and a ground vehicle's cached `Velocity`, over its
//! `Track` velocity (`base_vehicle::local_velocity_server`).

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

/// A ground vehicle whose model keeps no `Velocity` of its own (a crane's does: crane_vector).
fn ground(w: &World, e: Entity) -> bool {
    crate::deployable::ctx::is(w, e, "GroundVehicle") && super::hurt_tick::cached_velocity(w, e).is_none()
}

// GroundVehicle.Velocity: VehicleFixedUpdate's cached `GetLocalVelocity()`, which GetSpeed reads; ours
// keeps the one velocity (TODO: a vector whose cache lags the body's needs both)
crate::probe::inventory::submit! {
    Field {
        path: "<Velocity>k__BackingField",
        read: |w, e| ground(w, e).then(|| V::from(super::base_vehicle::local_velocity_server(w, e))),
        set: Some(|w, e, v| if ground(w, e) { set(w, e, v) } else { Err(crate::vector::fields::UNMODELLED.into()) }),
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "rigidBody.linearVelocity",
        read: |w, e| {
            #[cfg(feature = "physx")]
            if let Some(v) = super::car_px::velocity(w, e) {
                return Some(V::from(v));
            }
            crate::deployable::ctx::is(w, e, "BaseVehicle").then(|| V::from(super::base_vehicle::local_velocity_server(w, e)))
        },
        set: Some(set),
    }
}
