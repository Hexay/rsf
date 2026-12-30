//! Unity's transform sync on a modular car's Rigidbody (`Car::body`): an owner entity whose transform chain up to the
//! car was assigned since the last sync has its colliders' shapes re-placed and the automatic inertia re-derived
//! (`Body::sync_moved`). "Assigned" is a Bevy change tick on a pose component, as Unity's transform-change dispatch
//! flags any assignment. Syncs: any Rigidbody API with autoSyncTransforms on (AddExplosionForce), and the probe's
//! `rigidBody.*` reads. A conditional going off or on detaches or re-attaches its shapes at once.

use bevy_ecs::change_detection::{DetectChanges, Tick};
use bevy_ecs::prelude::*;
use rsf_physics::library::Trs;
use rsf_physics::rigid::body::Body;
use rsf_physics::rigid::shape_pose::{Owner, box_local_pose};
use rsf_vehicle::car::Car;

use super::ballista::pose::{entity_chain, parent};
use super::engine::Engine;
use crate::entity::Networkable;
use crate::entity::Transform;
use crate::entity::bounds::StoredRotation;
use crate::weapons::world_object::Parented;

fn car(world: &World, e: Entity) -> Option<&Car> {
    world.get::<Engine>(e).filter(|en| en.0.kind == rsf_vehicle::Kind::ModularCar).map(|en| &en.0.car)
}

fn car_mut(world: &mut World, e: Entity) -> Option<Mut<'_, Engine>> {
    world.get_mut::<Engine>(e).filter(|en| en.0.kind == rsf_vehicle::Kind::ModularCar)
}

/// A body path failed: a vector's is an unported path (panics); a live server's body is dropped, so the car carries on
/// as it did before live bodies (car_body_live).
pub fn failed(world: &mut World, car: Entity, why: &str) {
    let Some(mut en) = car_mut(world, car) else { return };
    if !en.0.car.live_body {
        unimplemented!("{why}")
    }
    tracing::debug!("car body dropped: {why}");
    en.0.car.body = Body::default();
    en.0.car.live_body = false;
    en.0.car.synced_tick = 0;
}

/// `car`'s body as it stands, no sync.
pub fn car_body(world: &World, e: Entity) -> Option<&Body> {
    car(world, e).map(|c| &c.body)
}

pub(crate) fn chain(world: &World, e: Entity) -> Vec<Trs> {
    entity_chain(world, e).into_iter().map(|l| Trs { position: l.position, rotation: l.rotation, scale: l.scale }).collect()
}

/// Whether a pose of `e` or an ancestor below `car` was assigned after `since`.
fn chain_changed(world: &World, mut e: Entity, car: Entity, since: Tick) -> bool {
    let now = world.read_change_tick();
    for _ in 0..8 {
        if e == car {
            return false;
        }
        let Ok(r) = world.get_entity(e) else { return false };
        let newer = |t: Option<Tick>| t.is_some_and(|t| t.is_newer_than(since, now));
        // a `Parented` one's local pose is there; its `Transform` is the world pose, written as the car moves
        let assigned = match r.get_ref::<Parented>() {
            Some(p) => newer(Some(p.last_changed())),
            None => newer(r.get_ref::<Transform>().map(|c| c.last_changed())) || newer(r.get_ref::<StoredRotation>().map(|c| c.last_changed())),
        };
        if assigned {
            return true;
        }
        let Some(p) = parent(world, e) else { return false };
        e = p;
    }
    false
}

/// Every car body counts as synced now: the probe syncs transforms before its pre read (tools/tap ProbePx), so a
/// vector's pre state is a synced one.
pub fn mark_all_synced(world: &mut World) {
    let tick = world.increment_change_tick().get();
    let mut q = world.query::<&mut Engine>();
    for mut en in q.iter_mut(world) {
        en.0.car.unsynced.clear();
        en.0.car.synced_tick = tick;
    }
}

/// `module`'s conditional `k` went inactive (`ConditionalObject.SetActive(false)`): its colliders' shapes leave
/// `car`'s actor now, not at a sync (`Body::remove_conditional_shapes`).
pub fn conditional_off(world: &mut World, car: Entity, module: Entity, k: usize) {
    let Some((id, prefab, Some(def))) = super::car_body_live::data(world, module) else { return };
    let off = super::car_body_live::deactivation_order(&def, &prefab.colliders, k);
    let Some(mut en) = car_mut(world, car) else { return };
    let removed = en.0.car.body.remove_conditional_shapes(id, k as u32, &off);
    if let Err(why) = removed {
        failed(world, car, &why);
    }
}

/// `module`'s conditional `k` went active, `active(j)` each conditional's state at that point of the refresh: its
/// detached colliders come back (`Body::attach_conditional_shapes`), each box placed from the transforms as they
/// stand; another kind keeps its stored pose, which only holds while its chain is unassigned since the last sync.
pub fn conditional_on(world: &mut World, car: Entity, module: Entity, k: usize, active: &dyn Fn(u32) -> bool) {
    let (Some(id), Some(c)) = (world.get::<Networkable>(module).map(|n| n.id.0), self::car(world, car)) else { return };
    if c.body.detached.is_empty() {
        return;
    }
    let (mut body, since) = (c.body.clone(), Tick::new(c.synced_tick));
    let body_chain = chain(world, car);
    let place = |o: &Owner| -> Result<_, String> {
        let e = crate::farming::entity_of(world, o.entity).ok_or_else(|| format!("shape pose: owner {} has no entity", o.entity))?;
        if o.kind == 1 {
            let mut collider = chain(world, e);
            collider.extend(o.levels.iter().copied());
            return Ok(Some(box_local_pose(&collider, o.center, &body_chain)));
        }
        if chain_changed(world, e, car, since) {
            return Err(format!("shape pose: collider kind {} not ported", o.kind));
        }
        Ok(None)
    };
    if let Err(why) = body.attach_conditional_shapes(id, k as u32, active, place) {
        return failed(world, car, &why);
    }
    if let Some(mut en) = car_mut(world, car) {
        en.0.car.body = body;
    }
}

/// The owners of `c`'s shapes whose chains below the car were assigned since its last sync.
fn moved_owners(world: &World, e: Entity, c: &Car) -> Vec<u64> {
    // never stamped: the body as a vector set it, which the probe read synced (the bench's pre checks run here)
    if c.synced_tick == 0 {
        return Vec::new();
    }
    let since = Tick::new(c.synced_tick);
    let mut ids: Vec<u64> = c.body.owners.iter().filter(|w| w.len() > 1).map(|w| u64::from(w[0]) | u64::from(w[1]) << 32).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.retain(|&id| c.unsynced.contains(&id) || crate::farming::entity_of(world, id).is_some_and(|x| chain_changed(world, x, e, since)));
    ids
}

/// `moved_owners` whose colliders are all boxes, the kind a sync can re-place.
pub(super) fn unsynced_boxes(world: &World, e: Entity) -> Vec<u64> {
    let Some(c) = car(world, e).filter(|c| c.live_body) else { return Vec::new() };
    let mut ids = moved_owners(world, e, c);
    ids.retain(|&id| c.body.owners.iter().filter_map(|w| rsf_physics::rigid::shape_pose::owner(w)).all(|o| o.entity != id || o.kind == 1));
    ids
}

/// The transform sync before a fixed step's FixedUpdates: a camper's barbecue its module's refresh moved gets its boxes
/// re-placed. TODO(exact): a moved collider that is no box keeps its old pose.
pub fn sync_step(world: &mut World, e: Entity) {
    let moved = unsynced_boxes(world, e);
    if moved.is_empty() {
        return;
    }
    match placed(world, e, &moved) {
        Some(Ok(body)) => set_synced(world, e, body),
        Some(Err(why)) => tracing::debug!("car sync: {why}"),
        None => {}
    }
}

/// `car`'s body with the `moved` owners' shapes re-placed.
fn placed(world: &World, e: Entity, moved: &[u64]) -> Option<Result<Body, String>> {
    let mut body = car(world, e)?.body.clone();
    let owner = |id: u64| crate::farming::entity_of(world, id).map(|x| chain(world, x));
    Some(body.sync_moved(moved, owner, &chain(world, e)).map(|()| body))
}

fn set_synced(world: &mut World, car: Entity, body: Body) {
    let tick = world.increment_change_tick().get();
    if let Some(mut en) = car_mut(world, car) {
        en.0.car.body = body;
        en.0.car.synced_tick = tick;
        en.0.car.unsynced.clear();
    }
}

/// `car`'s body as a sync leaves it: `Body::sync_moved` over the owners whose chains were assigned since the last.
pub fn synced(world: &World, e: Entity) -> Option<Result<Body, String>> {
    let c = car(world, e)?;
    let moved = moved_owners(world, e, c);
    if moved.is_empty() { Some(Ok(c.body.clone())) } else { placed(world, e, &moved) }
}

/// Runs the pending sync on `car`'s body in place.
pub fn sync(world: &mut World, car: Entity) -> Result<(), String> {
    if let Some(body) = synced(world, car).transpose()? {
        set_synced(world, car, body);
    }
    Ok(())
}
