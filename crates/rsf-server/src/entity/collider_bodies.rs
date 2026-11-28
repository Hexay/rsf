//! Entity colliders on a Rigidbody: PhysX keeps them in its dynamic scene-query pruner, which
//! orders them after every static in a query and moves them in place (`markForUpdate`); see
//! research/physics/query-order.md § Order model.

use bevy_ecs::prelude::*;
use rsf_physics::{Collider, ColliderRef, DynamicHandle};

use super::Networkable;
use super::child_colliders::BodyChild;
use super::colliders::{EntityColliders, EntityTriggers, RootBody, add_triggers, own_parts};
use crate::physics::Physics;
use crate::truth::Prefabs;

/// Whether `e`'s colliders sit on a Rigidbody: its prefab has one at the root (components.json
/// `Rigidbody` at `$path` ""), it is a ragdoll corpse (BaseCorpse.SetupRigidBody adds one), or they
/// are compound shapes of a parent's (`BodyChild`).
/// TODO(exact): Rigidbodies on child nodes (the library keeps no node names), `$active`.
pub fn in_dynamic_pruner(world: &World, e: Entity) -> bool {
    if world.get::<BodyChild>(e).is_some() {
        return super::bounds::parent_entity(world, e).is_some_and(|p| in_dynamic_pruner(world, p));
    }
    let prefab = world.get::<Networkable>(e).map(|n| n.prefab_id);
    let corpses = world.get_resource::<crate::combat::data::CombatData>().map(|d| &d.corpses);
    if prefab.zip(corpses).is_some_and(|(p, c)| c.contains_key(&p)) {
        return true;
    }
    let info = prefab.and_then(|p| world.get_resource::<Prefabs>()?.get(p));
    match info {
        Some(i) => root_rigidbody(i),
        None => world.get::<RootBody>(e).is_some(),
    }
}

/// Whether the prefab has a Rigidbody at its root (components.json `Rigidbody` at `$path` "").
pub fn root_rigidbody(info: &crate::truth::PrefabInfo) -> bool {
    info.components.rigidbodies.iter().any(String::is_empty)
}

/// Adds one of `e`'s colliders to its pruner ([`in_dynamic_pruner`]).
pub fn add(world: &World, e: Entity, phys: &Physics, c: Collider) -> DynamicHandle {
    if in_dynamic_pruner(world, e) { phys.world.add_dynamic_body(c) } else { phys.world.add_dynamic(c) }
}

/// A move of a body entity whose parts are the same colliders as before: each one's new geometry
/// in place (PhysX `markForUpdate`, not a remove and re-add), the triggers rebuilt. `false` when
/// it can't (not a body, or the parts changed): the caller rebuilds them.
/// TODO(exact): Unity's transform-sync order of the dirty marks across entities.
pub fn move_in_place(world: &mut World, e: Entity) -> bool {
    let Some(phys) = world.get_resource::<Physics>().cloned() else { return false };
    let Some(handles) = world.get::<EntityColliders>(e).map(|c| c.0.clone()) else { return false };
    if !in_dynamic_pruner(world, e) || !handles.iter().all(|&h| phys.world.on_body(h)) {
        return false;
    }
    let Some(own) = own_parts(world, e, &phys) else { return false };
    let same = own.parts.len() == handles.len()
        && handles.iter().zip(&own.parts).all(|(&h, c)| phys.world.describe(ColliderRef::Dynamic(h)) == Some((c.layer, c.owner)));
    if !same {
        return false;
    }
    if let Some(t) = world.entity_mut(e).take::<EntityTriggers>() {
        for h in t.0 {
            phys.world.remove_trigger(h);
        }
    }
    add_triggers(world, e, &phys, own.triggers);
    for (h, c) in handles.into_iter().zip(own.parts) {
        phys.world.set_dynamic_geom(h, c.geom, c.px);
    }
    if let Some(s) = own.shape {
        world.entity_mut(e).insert(s);
    }
    true
}
