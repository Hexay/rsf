//! A booted save's bodies enter the scene in vanilla's order. Its island list follows that order, a slot left early
//! goes to the list's last member, and the solver takes the islands' contacts from the list's end in blocks of four;
//! those left over are solved one by one, which rounds differently.
//! `SaveRestore.Load` first creates every entity in file order (`Awake`: the Rigidbodies the prefabs carry), then
//! spawns and loads them in the same order: there a corpse and a dropped item get their Rigidbody (`BaseCorpse` and
//! `DroppedItem.SetupRigidbody`), and a car whose modules bring it to `AGGREGATE_SHAPES` leaves the scene and comes back.
//! A replay window's save has the running vanilla's history instead: its bodies join in `bodies::add_pending`.
//! TODO(exact): a sidecar's second body and joint (the merged islands free a slot), and the resting balloons.

use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::prelude::*;

use super::{Scene, actor_pose, bodies, cars, rides, wheel_ids, wheel_stand_ins};
use crate::vehicle::attached_modules::{live_save, load_order};

/// At the scene's first step, `wheel_ids` synced.
pub(super) fn join(world: &mut World) {
    if live_save(world) {
        return;
    }
    let order = load_order(world);
    let mut pending: EntityHashMap<bodies::Waiting> = bodies::waiting(world).into_iter().map(|w| (w.0, w)).collect();
    let (cars, rides, stand_ins) = (cars::wanted(world), rides::wanted(world), wheel_stand_ins::wanted(world));
    for &e in &order {
        if pending.contains_key(&e) {
            if !bodies::made_at_spawn(world, e)
                && let Some(w) = pending.remove(&e)
            {
                bodies::join(world, w);
            }
        } else if cars.contains(&e) {
            join_car(world, e);
        } else if rides.contains(&e) {
            rides::join(world, e);
        } else if let Some(w) = stand_ins.iter().find(|w| w.e == e) {
            wheel_stand_ins::add(world, w);
        }
    }
    let crossed = wheel_ids::crossings(world, &order);
    for e in order {
        if let Some(w) = pending.remove(&e) {
            bodies::join(world, w);
        }
        for &(_, car) in crossed.iter().filter(|c| c.0 == e) {
            reinsert_car(world, car);
        }
    }
}

/// `e` enters the scene at rest.
fn join_car(world: &mut World, e: Entity) {
    let asleep = actor_pose::saved_asleep(world, e);
    if let Err(why) = cars::add(world, e, ([0.0; 3], [0.0; 3]), asleep) {
        tracing::debug!("physx car: {why}");
    }
}

fn reinsert_car(world: &mut World, e: Entity) {
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let Some(i) = s.cars.iter().position(|c| c.e == e) else { return };
    s.forget_tows(e);
    s.cars.remove(i).leave(&mut s.world);
    join_car(world, e);
}
