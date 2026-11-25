//! Unity's transform sync on a modular car's Rigidbody (`Car::body`): a child entity's assigned transform re-places
//! its colliders' shapes and re-derives the automatic inertia at the next sync (`Body::sync_moved`). Syncs: any
//! Rigidbody API with autoSyncTransforms on (AddExplosionForce), and the probe's `rigidBody.*` reads.

use bevy_ecs::prelude::*;
use rsf_physics::library::Trs;
use rsf_physics::rigid::body::Body;

use super::ballista::pose::{entity_chain, root_parent};
use super::engine::Engine;
use crate::entity::Networkable;

/// `car`'s body as it stands, no sync.
pub fn car_body(world: &World, car: Entity) -> Option<&Body> {
    world.get::<Engine>(car).filter(|en| en.0.kind == rsf_vehicle::Kind::ModularCar).map(|en| &en.0.car.body)
}

fn chain(world: &World, e: Entity) -> Vec<Trs> {
    entity_chain(world, e).into_iter().map(|l| Trs { position: l.position, rotation: l.rotation, scale: l.scale }).collect()
}

/// `e`'s transform was assigned: queue its net id on its root car's body. TODO(exact): only the camper refresh's
/// child poses mark; other transform writes under a car (module attach, sockets) don't yet.
pub fn mark_moved(world: &mut World, e: Entity) {
    let (car, Some(id)) = (root_parent(world, e), world.get::<Networkable>(e).map(|n| n.id.0)) else { return };
    if let Some(mut en) = world.get_mut::<Engine>(car).filter(|en| en.0.kind == rsf_vehicle::Kind::ModularCar)
        && !en.0.car.body.moved.contains(&id)
    {
        en.0.car.body.moved.push(id);
    }
}

/// `module`'s conditional `k` went inactive (`ConditionalObject.SetActive(false)`): its colliders' shapes leave
/// `car`'s actor now, not at a sync (`Body::remove_conditional_shapes`). TODO(exact): one going active re-attaches
/// shapes the record doesn't hold; ours keeps the list as it stands.
pub fn conditional_off(world: &mut World, car: Entity, module: Entity, k: usize) {
    let Some(id) = world.get::<Networkable>(module).map(|n| n.id.0) else { return };
    let Some(mut en) = world.get_mut::<Engine>(car).filter(|en| en.0.kind == rsf_vehicle::Kind::ModularCar) else { return };
    if let Err(why) = en.0.car.body.remove_conditional_shapes(id, k as u32) {
        unimplemented!("{why}")
    }
}

/// `car`'s body as a sync leaves it: `Body::sync_moved` over the world's transform chains.
pub fn synced(world: &World, car: Entity) -> Option<Result<Body, String>> {
    let mut body = car_body(world, car)?.clone();
    if body.moved.is_empty() {
        return Some(Ok(body));
    }
    let owner = |id: u64| crate::farming::entity_of(world, id).map(|e| chain(world, e));
    Some(body.sync_moved(owner, &chain(world, car)).map(|()| body))
}

/// Runs the pending sync on `car`'s body in place.
pub fn sync(world: &mut World, car: Entity) -> Result<(), String> {
    let Some(body) = synced(world, car).transpose()? else { return Ok(()) };
    if let Some(mut en) = world.get_mut::<Engine>(car) {
        en.0.car.body = body;
    }
    Ok(())
}
