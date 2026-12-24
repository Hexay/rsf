//! A modular car hierarchy's `transform.position`/`rotation` as Unity composes it (rsf-unity's Transform over
//! `ballista::pose::entity_chain`), held at pre: a vector names the first level whose world pose
//! differs (research/vehicles/exact-pass.md § Car rigidbody pass). `Parented` children are not
//! covered.

use bevy_ecs::prelude::*;

use super::ballista::pose::{entity_chain, root_parent};
use crate::math::unity::transform::{world_position, world_rotation};
use crate::probe::V;
use crate::watch::Field;

fn in_car(w: &World, e: Entity) -> bool {
    w.get::<crate::weapons::world_object::Parented>(e).is_none() && super::prefab(w, root_parent(w, e)).is_some_and(|i| i.is("ModularCar"))
}

/// A restored child in a car hierarchy: its Transform holds the local pose `entity_chain` reads.
pub(crate) fn local_child(w: &World, e: Entity) -> bool {
    in_car(w, e) && root_parent(w, e) != e
}

/// In a car hierarchy with the quaternion its transform was assigned. A save keeps only the
/// Euler, which rebuilds neither a re-placed child's quaternion nor a spawned module's socket one.
fn held_in_car(w: &World, e: Entity) -> bool {
    in_car(w, e) && crate::entity::bounds::held_rotation(w, e).is_some()
}

crate::probe::inventory::submit! {
    Field {
        path: "transform.position",
        read: |w, e| in_car(w, e).then(|| V::from(world_position(&entity_chain(w, e)))),
        set: None,
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "transform.localRotation",
        read: |w, e| held_in_car(w, e).then(|| crate::entity::bounds::held_rotation(w, e).map(V::from))?,
        set: None,
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "transform.rotation",
        read: |w, e| held_in_car(w, e).then(|| V::from(world_rotation(&entity_chain(w, e)))),
        set: None,
    }
}
