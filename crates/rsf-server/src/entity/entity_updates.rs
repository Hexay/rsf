//! The admitted players' queued snapshots (BasePlayer.SendEntityUpdates with
//! `server.UsePlayerUpdateJobs` 3, vanilla's default): every pair is gathered first, then sent.

use std::collections::HashSet;

use bevy_ecs::prelude::*;

use super::groups::Subscriber;
use super::net_queue::NetworkQueue;
use super::network::update_batch;
use super::player::Player;
use super::save::{send_asked_snapshot, should_network_to_native};
use super::{NetIndex, Networkable};

/// One queued snapshot: viewer, entity, and whether it goes unordered.
type Pair = (Entity, Entity, bool);

/// port: BasePlayer.SendEntityUpdates(BasePlayer[], ReadOnlySpan<int>) — per admitted player, a
/// batch of its SnapshotQueue, then of its update queue ([`NetworkQueue::gather`]; an entity in
/// both goes once: `alreadyScheduledPairs`), each kept only if it `ShouldNetworkTo` the player now; then
/// SendEntitySnapshots: a dependency chain whose every entity has a valid network cache for that
/// connection goes unordered, any other ordered. Gotcha: every pair is classified before any is
/// sent, so two viewers flushing the same frame both get an uncached entity ordered. Send order
/// is the gather order (vanilla sends the unordered chains from worker threads).
#[crate::probe::hit]
pub fn send_entity_updates(world: &mut World, admitted: &[Entity]) {
    let mut pairs: Vec<Pair> = Vec::new();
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
            classify(world, viewer, &targets, &mut pairs);
        }
    }
    for (viewer, target, unordered) in pairs {
        send_asked_snapshot(world, viewer, target, !unordered);
    }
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
/// one queue's targets: an entity chains to its root (its nearest ancestor not gathered before it
/// in this queue); a chain goes unordered when none of it needs serialization.
/// port: BasePlayer.SendEntitySnapshots.FilterPairsForThreads
#[crate::probe::hit]
fn classify(world: &World, viewer: Entity, targets: &[Entity], pairs: &mut Vec<Pair>) {
    let Some(conn) = world.get::<Subscriber>(viewer).map(|s| s.conn) else {
        return;
    };
    let mut processed: HashSet<Entity> = HashSet::new();
    let mut roots = Vec::with_capacity(targets.len());
    for &t in targets {
        let mut root = t;
        while let Some(p) = parent(world, root).filter(|p| processed.contains(p)) {
            root = p;
        }
        roots.push(root);
        processed.insert(t);
    }
    let needs: HashSet<Entity> = targets
        .iter()
        .zip(&roots)
        .filter(|&(&t, _)| !super::net_cache::cached_for(world, t, viewer, conn))
        .map(|(_, &r)| r)
        .collect();
    pairs.extend(targets.iter().zip(&roots).map(|(&t, r)| (viewer, t, !needs.contains(r))));
}

/// `GetParentEntity`: a held entity's player, else a child's parent.
fn parent(world: &World, e: Entity) -> Option<Entity> {
    super::held::owner_player(world, e).or_else(|| crate::children::parent_of(world, e))
}
