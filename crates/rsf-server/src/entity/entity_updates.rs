//! The admitted players' queued snapshots (BasePlayer.SendEntityUpdates with
//! `server.UsePlayerUpdateJobs` 3, vanilla's default): every pair is gathered first, then sent.

use std::collections::HashSet;

use bevy_ecs::prelude::*;

use super::groups::Subscriber;
use super::net_queue::NetworkQueue;
use super::network::update_batch;
use super::player::Player;
use super::save::{send_asked_snapshot, should_network_to_native};
use super::{NetId, NetIndex, Networkable};

/// One queued snapshot: viewer, entity, and whether it goes unordered.
type Pair = (Entity, Entity, bool);

/// port: BasePlayer.SendEntityUpdates(BasePlayer[], ReadOnlySpan<int>) — per admitted player, a
/// batch of its SnapshotQueue, then of its update queue ([`NetworkQueue::gather`]; an entity in
/// both goes once: `alreadyScheduledPairs`), each kept only if it `ShouldNetworkTo` the player now; then
/// SendEntitySnapshots: a dependency chain whose every entity has a valid network cache for that
/// connection goes unordered, any other ordered. Gotcha: every pair is classified before any is
/// sent, so two viewers flushing the same frame both get an uncached entity ordered. Send order
/// is the chain order ([`classify`]; vanilla sends the unordered chains from worker threads).
#[crate::probe::hit]
pub fn send_entity_updates(world: &mut World, admitted: &[Entity]) {
    let mut pairs: Vec<Pair> = Vec::new();
    let mut with_children: Option<HashSet<Entity>> = None;
    for &viewer in admitted {
        let Some(batch) = world.get::<Player>(viewer).map(update_batch) else {
            continue;
        };
        if world.get::<Subscriber>(viewer).is_none() {
            continue;
        }
        let mut scheduled = HashSet::new();
        for pick in [snapshot_queue, update_queue] {
            let found = gather_from(world, viewer, pick, batch, &mut scheduled);
            let targets: Vec<Entity> = found.into_iter().filter(|&t| network_to(world, t, viewer)).collect();
            if targets.len() > 1 && with_children.is_none() {
                with_children = Some(parents(world));
            }
            classify(world, viewer, &targets, with_children.as_ref().unwrap_or(&HashSet::new()), &mut pairs);
        }
    }
    let now = world.resource::<crate::sim::SimTime>().now;
    for &viewer in admitted {
        let sent = pairs.iter().filter(|p| p.0 == viewer).map(|p| p.1).collect();
        if let Some(mut sub) = world.get_mut::<Subscriber>(viewer) {
            sub.flushed = Some((now, sent));
        }
    }
    for (viewer, target, unordered) in pairs {
        send_asked_snapshot(world, viewer, target, !unordered);
    }
}

/// port: BasePlayer.SendEntityUpdate — the direct path (SendCompleteSnapshot), not the jobs one: the SnapshotQueue, then
/// the update queue, up to `batch + 1` of each, every one ordered, one in both sent twice.
/// inlines: BasePlayer.SendEntityUpdates(NetworkQueueList), BasePlayer.SendEntitySnapshot
#[crate::probe::hit]
pub fn send_entity_update(world: &mut World, viewer: Entity) {
    let Some(batch) = world.get::<Player>(viewer).map(update_batch) else { return };
    for pick in [snapshot_queue, update_queue] {
        let Some(mut sub) = world.get_mut::<Subscriber>(viewer) else { return };
        let queue = pick(&mut sub);
        let ids: Vec<NetId> = queue.iter().take(batch + 1).collect();
        for &id in &ids {
            queue.remove(id);
        }
        for id in ids {
            let Some(&target) = world.resource::<NetIndex>().0.get(&id) else { continue };
            if network_to(world, target, viewer) {
                send_asked_snapshot(world, viewer, target, true);
            }
        }
    }
}

/// `root`'s descendants in `viewer`'s update queue (queue order), taken out of it and kept if they
/// still `ShouldNetworkTo` it: the rest of a chain whose root a pinned step sends
/// (`puppet::deliver_held`). Gotcha: not the SnapshotQueue; a subscription batch sends children
/// without their root (gather8-reach-w1 sf 74323, from cache).
pub fn take_queued_descendants(world: &mut World, viewer: Entity, root: Entity) -> Vec<Entity> {
    let Some(sub) = world.get::<Subscriber>(viewer) else {
        return Vec::new();
    };
    let index = &world.resource::<NetIndex>().0;
    let kids: Vec<(NetId, Entity)> = sub
        .update_queue
        .iter()
        .filter_map(|id| index.get(&id).filter(|&&e| descends(world, e, root)).map(|&e| (id, e)))
        .collect();
    if let Some(mut sub) = world.get_mut::<Subscriber>(viewer) {
        for &(id, _) in &kids {
            sub.update_queue.remove(id);
        }
    }
    kids.into_iter().map(|(_, e)| e).filter(|&e| network_to(world, e, viewer)).collect()
}

fn descends(world: &World, mut e: Entity, root: Entity) -> bool {
    // gotcha: bounded, so a parent cycle can't hang the flush
    for _ in 0..16 {
        match parent(world, e) {
            Some(p) if p == root => return true,
            Some(p) => e = p,
            None => return false,
        }
    }
    false
}

/// [`classify`]'s FilterPairsForThreads rule for one chain: ordered when any of it needs
/// serialization for `viewer`.
pub fn chain_ordered(world: &World, viewer: Entity, chain: &[Entity]) -> bool {
    let Some(conn) = world.get::<Subscriber>(viewer).map(|s| s.conn) else {
        return true;
    };
    chain.iter().any(|&t| !super::net_cache::cached_for(world, t, viewer, conn))
}

fn snapshot_queue(s: &mut Subscriber) -> &mut NetworkQueue {
    &mut s.snapshot_queue
}

fn update_queue(s: &mut Subscriber) -> &mut NetworkQueue {
    &mut s.update_queue
}

/// One of `viewer`'s queues gathered, the entities resolved through `NetIndex` (a missing one is
/// vanilla's destroyed `null`).
fn gather_from(
    world: &mut World,
    viewer: Entity,
    pick: fn(&mut Subscriber) -> &mut NetworkQueue,
    batch: usize,
    scheduled: &mut HashSet<Entity>,
) -> Vec<Entity> {
    let Some(mut sub) = world.get_mut::<Subscriber>(viewer) else {
        return Vec::new();
    };
    let mut queue = std::mem::take(pick(&mut sub));
    let index = &world.resource::<NetIndex>().0;
    let found = queue.gather(batch, scheduled, |id| index.get(&id).copied());
    if let Some(mut sub) = world.get_mut::<Subscriber>(viewer) {
        *pick(&mut sub) = queue;
    }
    found
}

/// port: BaseEntity.ShouldNetworkTo — `should_network_to`, and
/// the viewer subscribes to the entity's group; a held entity inherits its player's (a player
/// always reaches itself). A plugin's CanNetworkTo answers for both.
#[crate::probe::hit]
fn network_to(world: &mut World, target: Entity, viewer: Entity) -> bool {
    if let Some(answer) = crate::plugins::net_hooks::can_network_to(world, target, viewer) {
        return answer;
    }
    if !should_network_to_native(world, target, viewer) {
        return false;
    }
    let root = super::held::owner_player(world, target).unwrap_or(target);
    if root == viewer {
        return true;
    }
    networkable_should_network_to(world, root, viewer)
}

/// port: BaseNetworkable.ShouldNetworkTo — no group: every viewer; else the viewer subscribes to it.
#[crate::probe::hit]
fn networkable_should_network_to(world: &World, e: Entity, viewer: Entity) -> bool {
    let Some(g) = world.get::<Networkable>(e).and_then(|n| n.group) else {
        return true;
    };
    world.get::<Subscriber>(viewer).is_some_and(|s| s.subscribed.contains(&g))
}

/// port: BasePlayer.BuildSnapshotDependencyChains —
/// one queue's targets as chains: an entity chains to its root (its nearest ancestor gathered
/// before it in this queue). Chains keyed by root, in first-key order (one with children
/// keys its own), then each childless unchained entity alone. A chain goes unordered when none of
/// it needs serialization; pairs are pushed in chain order.
/// port: BasePlayer.SendEntitySnapshots.FilterPairsForThreads
#[crate::probe::hit]
fn classify(world: &World, viewer: Entity, targets: &[Entity], parents: &HashSet<Entity>, pairs: &mut Vec<Pair>) {
    let Some(conn) = world.get::<Subscriber>(viewer).map(|s| s.conn) else {
        return;
    };
    let mut processed: HashSet<Entity> = HashSet::new();
    let mut keyed: Vec<(Entity, Vec<Entity>)> = Vec::new();
    let mut singles = Vec::new();
    for &t in targets {
        let mut root = t;
        while let Some(p) = parent(world, root).filter(|p| processed.contains(p)) {
            root = p;
        }
        if targets.len() > 1 && (root != t || parents.contains(&t)) {
            match keyed.iter_mut().find(|(r, _)| *r == root) {
                Some((_, chain)) => chain.push(t),
                None => keyed.push((root, vec![t])),
            }
        } else {
            singles.push(vec![t]);
        }
        processed.insert(t);
    }
    for chain in keyed.into_iter().map(|(_, c)| c).chain(singles) {
        let unordered = chain.iter().all(|&t| super::net_cache::cached_for(world, t, viewer, conn));
        pairs.extend(chain.into_iter().map(|t| (viewer, t, unordered)));
    }
}

/// `GetParentEntity`: a held entity's player, a parented player's platform, else a child's parent.
fn parent(world: &World, e: Entity) -> Option<Entity> {
    super::held::owner_player(world, e).or_else(|| super::hierarchy_port::get_parent_entity(world, e))
}

/// `ChildCount != 0`: every entity some entity's [`parent`] names.
fn parents(world: &mut World) -> HashSet<Entity> {
    let mut set = crate::children::parents(world);
    let owners: Vec<NetId> = world.query::<&super::held::Held>().iter(world).filter_map(|h| h.owner).collect();
    let platforms: Vec<Entity> = world.query::<&Player>().iter(world).filter_map(|p| p.parent.map(|p| p.entity)).collect();
    set.extend(platforms);
    let index = &world.resource::<NetIndex>().0;
    set.extend(owners.iter().filter_map(|id| index.get(id).copied()));
    set
}
