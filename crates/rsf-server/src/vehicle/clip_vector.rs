//! Vector state paths of a mountable's prefab constants (`crate::watch::Field`, read-only: the
//! truth's values), and a vehicle's `childVehicles` / a car seat's `associatedSeatingModule`.

use bevy_ecs::prelude::*;

use super::clip;
use crate::probe::V;
use crate::watch::Field;

fn is(w: &World, e: Entity, t: &str) -> bool {
    super::prefab(w, e).is_some_and(|i| i.is(t))
}

crate::probe::inventory::submit! {
    Field { path: "clippingAndVisChecks", read: |w, e| clip(w, e).map(|c| V::Bool(c.checks)), set: None }
}

crate::probe::inventory::submit! {
    Field { path: "clippingCheckRadius", read: |w, e| clip(w, e).map(|c| V::F32(c.radius)), set: None }
}

crate::probe::inventory::submit! {
    // ClippingCheckLocation: HeadOnly = 0, WholeBody = 1
    Field { path: "clippingChecksLocation", read: |w, e| clip(w, e).map(|c| V::Int(if c.head_only { 0 } else { 1 })), set: None }
}

crate::probe::inventory::submit! {
    Field { path: "modifiesPlayerCollider", read: |w, e| clip(w, e).map(|c| V::Bool(c.collider_radius.is_some())), set: None }
}

crate::probe::inventory::submit! {
    Field {
        path: "checkVehicleClipping",
        read: |w, e| clip(w, e).filter(|_| is(w, e, "BaseVehicle")).map(|c| V::Bool(c.vehicle_clipping)),
        set: None,
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "associatedSeatingModule",
        read: |w, e| is(w, e, "ModularCarSeat").then(|| crate::children::parent_of(w, e).map_or(V::Null, |m| V::ent(w, m))),
        set: None,
    }
}

/// `childVehicles`: the car modules parented to `v`, in net id order.
fn child_vehicles(w: &World, v: Entity) -> V {
    let mut ids: Vec<u64> = w
        .resource::<crate::entity::NetIndex>()
        .0
        .iter()
        .filter(|&(_, &c)| crate::children::parent_of(w, c) == Some(v) && is(w, c, "BaseVehicleModule"))
        .map(|(id, _)| id.0)
        .collect();
    ids.sort_unstable();
    V::Json(ids.into())
}

crate::probe::inventory::submit! {
    Field { path: "childVehicles", read: |w, e| is(w, e, "BaseVehicle").then(|| child_vehicles(w, e)), set: None }
}
