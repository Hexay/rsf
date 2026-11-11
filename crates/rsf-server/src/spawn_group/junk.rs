//! The save's junk piles: each one's prefab groups awake at load, and its
//! `SpawnInitialCoroutine` — `WaitForSeconds(1)`, then per `spawngroups` entry a
//! `waitForEndOfFrame` and its SpawnInitial, so one group per frame end. TODO: piles spawned
//! later (spawn populations) and the pile's timeout / empty checks.

use bevy_ecs::prelude::*;

use super::{SpawnGroups, npc, spawn};
use crate::entity::{Networkable, Transform};
use crate::sim::SimTime;
use crate::spawn::quat::Quat;
use crate::truth::Prefabs;

/// A pile's coroutine: its groups (live indices, `spawngroups` order), the next one, and the
/// frame that spawned the last.
#[derive(Debug, Clone)]
struct Coroutine {
    until: f32,
    groups: Vec<usize>,
    next: usize,
    last: Option<u64>,
}

#[derive(Resource, Debug, Default)]
pub struct Coroutines(Vec<Coroutine>);

#[crate::probe::hit]
/// port: JunkPile.ServerInit of the restored piles, in load order — the groups' Awake
/// (load-time draws: call before lockstep's stream) and `StartCoroutine(SpawnInitialCoroutine)`.
pub fn install(world: &mut World) {
    // saved::load spawns in file order, so the entity index is the load order
    let all: Vec<_> =world.query::<(Entity, &Networkable)>().iter(world).map(|(e, n)| (e.index(), e, n.prefab_id)).collect();
    let prefabs = world.resource::<Prefabs>();
    let mut piles: Vec<_> = all.into_iter().filter(|p| prefabs.get(p.2).is_some_and(|i| i.is("JunkPile"))).collect();
    piles.sort_unstable();
    let mut out = Vec::new();
    for (_, e, prefab) in piles {
        let Some(order) = world.get_resource::<SpawnGroups>().and_then(|s| s.dwellings.get(&prefab)).map(|d| d.spawn_groups.clone()) else { continue };
        let Some(tf) = world.get::<Transform>(e).copied() else { continue };
        let live = npc::dwelling_awake(world, prefab, tf.position, Quat::euler(tf.rotation));
        let groups = order.iter().filter_map(|&g| live.get(g).copied()).collect();
        out.push(Coroutine { until: 1.0, groups, next: 0, last: None });
    }
    world.insert_resource(Coroutines(out));
}

/// End of frame: each resumed pile's next group.
pub fn end_of_frame(world: &mut World) {
    let Some(mut c) = world.remove_resource::<Coroutines>() else { return };
    let (time, frame) = (crate::determinism::start::time(world), world.resource::<SimTime>().frame);
    for co in &mut c.0 {
        if time >= co.until && co.last != Some(frame) && co.next < co.groups.len() {
            spawn::spawn_initial(world, co.groups[co.next]);
            co.next += 1;
            co.last = Some(frame);
        }
    }
    c.0.retain(|co| co.next < co.groups.len());
    world.insert_resource(c);
}
