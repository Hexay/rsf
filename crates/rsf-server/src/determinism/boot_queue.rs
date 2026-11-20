//! Invokes a fresh boot queues before lockstep's start list exists (the population fill, the
//! junk piles): vanilla's start list has them, registered at time 0 (tools/tap det-invokes.txt
//! frame 0). Held while [`open`], carried into the start list.

use std::collections::HashSet;

use bevy_ecs::prelude::*;

use crate::entity::invoke_handler::{InvokeAction, Key};
use crate::entity::Networkable;
use crate::truth::Prefabs;

#[derive(Resource, Default)]
struct BootQueue(Vec<InvokeAction>);

/// Hold the invokes queued from now until [`take`].
pub fn open(world: &mut World) {
    world.init_resource::<BootQueue>();
}

/// `QueueAdd` while held (a later add of its key replaces it).
pub fn hold(world: &mut World, a: InvokeAction) {
    let Some(mut q) = world.get_resource_mut::<BootQueue>() else { return };
    q.0.retain(|x| x.key != a.key);
    q.0.push(a);
}

/// `CancelInvoke` while held.
pub fn cancel(world: &mut World, sender: Entity, method: &'static str) {
    if let Some(mut q) = world.get_resource_mut::<BootQueue>() {
        q.0.retain(|x| x.key.sender != sender || x.key.method != method);
    }
}

/// The held invokes of live senders that `list` (the start list's own rows, which keep their
/// place keys) lacks, keyed as its rows; holding ends.
pub fn take(world: &mut World, list: &[(String, String, InvokeAction)]) -> Vec<(String, String, InvokeAction)> {
    let Some(q) = world.remove_resource::<BootQueue>() else { return Vec::new() };
    let have: HashSet<Key> = list.iter().map(|r| r.2.key).collect();
    let prefabs = world.resource::<Prefabs>();
    q.0.into_iter()
        .filter(|a| !have.contains(&a.key))
        .filter_map(|a| {
            let net = world.get::<Networkable>(a.key.sender)?;
            let info = prefabs.get(net.prefab_id)?;
            let place = super::place::entity_place(world, a.key.sender)?;
            let site = format!("{}/{}/{place}", info.type_name, a.key.method);
            Some((format!("{site}/{:020}", a.id), site, a))
        })
        .collect()
}
