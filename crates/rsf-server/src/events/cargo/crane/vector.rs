//! The vector harness's view of a crane (crate::vector): its fields by vanilla name. Prefab
//! constants are read from `CraneData` and must already hold vanilla's value.

use bevy_ecs::prelude::{Entity, World};

use super::Crane;
use super::data::CraneData;
use crate::probe::{V, inventory};

/// A `CraneData` constant, read off a crane entity.
fn constant(w: &World, e: Entity, f: fn(&CraneData) -> V) -> Option<V> {
    w.get::<Crane>(e)?;
    w.get_resource::<CraneData>().map(f)
}

inventory::submit! {
    crate::watch::Field { path: "LockTime", read: |w, e| constant(w, e, |d| V::F32(d.lock_time)), set: None }
}

inventory::submit! {
    crate::watch::Field { path: "MaxMoveDistance", read: |w, e| constant(w, e, |d| V::F32(d.max_move_distance)), set: None }
}

inventory::submit! {
    crate::watch::Field {
        path: "PickedUpObjectRotationSpeed",
        read: |w, e| constant(w, e, |d| V::F32(d.rotation_speed)),
        set: None,
    }
}

inventory::submit! {
    crate::watch::Field { path: "MaxContainerStackSize", read: |w, e| constant(w, e, |d| V::from(d.max_stack)), set: None }
}

inventory::submit! {
    crate::watch::Field { path: "grabOffset", read: |w, e| constant(w, e, |d| V::from(d.grab_offset)), set: None }
}

inventory::submit! {
    crate::watch::Field {
        path: "transform.rotation",
        read: |w, e| {
            if w.get::<Crane>(e).is_some() {
                return Some(V::from(crate::entity::bounds::transform_rotation(w, e)));
            }
            crate::events::is(w, e, "CargoShipContainer").then(|| V::from(super::container::pose(w, e).1))
        },
        set: None,
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "lockOnTime",
        read: |w, e| w.get::<Crane>(e).map(|c| V::F32(c.lock_on_time)),
        set: Some(|w, e, v| {
            let t = rsf_vectors::format::f32_of(v).ok_or("not a float")?;
            w.get_mut::<Crane>(e).ok_or("no Crane")?.lock_on_time = t;
            Ok(())
        }),
    }
}
