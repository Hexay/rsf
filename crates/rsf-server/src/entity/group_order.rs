//! `Group.networkables` order at a spawn. `BaseNetworkable.Spawn` runs `UpdateNetworkGroup` after
//! `ServerInit`: what `ServerInit` spawned with a group of its own (a map marker) joined before the
//! entity, and the children that take its group (`OnNetworkGroupChange`) join after it.

use std::collections::HashSet;

use bevy_ecs::prelude::*;

use super::groups::{GlobalBroadcast, Groups, Subscriber, SubscriberIndex, switch_group};
use super::{NetId, NetIndex, Networkable};

/// A boot's records leave the groups `saved::spawn` put them in; each joins again as it spawns ([`boot_spawn`]).
// TODO(exact): vanilla spawns a saved child unparented, in the cell of its parent-local position, and its later leave reorders that cell
pub fn open_boot(world: &mut World, records: &[(u64, Entity)]) {
    let ids: HashSet<NetId> = records.iter().map(|&(id, _)| NetId(id)).collect();
    world.resource_mut::<Groups>().retain(|id| !ids.contains(&id));
}

/// SaveRestore.Load's `Spawn` of the record `e`: `server_init`, then its group.
pub fn boot_spawn(world: &mut World, e: Entity, server_init: impl FnOnce(&mut World)) {
    let group = |world: &World| world.get::<Networkable>(e).and_then(|n| Some((n.id, n.group?)));
    let before = group(world).map(|(_, g)| (g, world.resource::<Groups>().members(g).len()));
    server_init(world);
    let Some((id, g)) = group(world) else { return };
    let members = world.resource::<Groups>().members(g);
    let from = before.filter(|&(b, _)| b == g).map_or(members.len(), |(_, n)| n.min(members.len()));
    let inherits: HashSet<NetId> = members[from..].iter().copied().filter(|&m| follows(world, m, e)).collect();
    world.resource_mut::<Groups>().join_between(g, id, from, |m| inherits.contains(&m));
}

/// Whether `id` took its group from `root`, an ancestor.
fn follows(world: &World, id: NetId, root: Entity) -> bool {
    let Some(&e) = world.resource::<NetIndex>().0.get(&id) else { return false };
    if e == root || world.get::<GlobalBroadcast>(e).is_some() {
        return false;
    }
    // gotcha: bounded, so a parent cycle can't hang
    std::iter::successors(Some(e), |&at| super::networkable_port::get_parent_entity(world, at)).take(64).any(|at| at == root)
}

/// `markers` spawns the map markers `root`'s `ServerInit` makes. Ours joined `root` at its creation: that
/// join and its viewers' queueing are taken back (nothing came after them) and done after the markers'.
pub fn after_markers(world: &mut World, root: Entity, markers: impl FnOnce(&mut World)) {
    let joined = world.get::<Networkable>(root).and_then(|n| Some((n.id, n.group?)));
    let Some((id, g)) = joined.filter(|&(id, g)| world.resource::<Groups>().members(g).last() == Some(&id)) else {
        return markers(world);
    };
    let viewers = world.resource::<Groups>().subscribers(g).to_vec();
    world.resource_mut::<Groups>().leave(g, id);
    for conn in viewers {
        let viewer = world.resource::<SubscriberIndex>().0.get(&conn).copied();
        if let Some(mut s) = viewer.and_then(|v| world.get_mut::<Subscriber>(v)) {
            s.update_queue.remove(id);
        }
    }
    if let Some(mut n) = world.get_mut::<Networkable>(root) {
        n.group = None;
    }
    markers(world);
    switch_group(world, root, g);
}
