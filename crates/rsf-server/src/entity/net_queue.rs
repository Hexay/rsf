//! `BasePlayer.NetworkQueueList`: a `HashSet<BaseNetworkable>` whose enumeration order is its
//! slot order (Unity's System.Core HashSet): `Remove` pushes the slot onto a LIFO free list, an
//! add refills the last freed slot else appends, and emptying it (or `Clear`) drops every slot.
//! The hash only picks buckets, so the order needs no instance ids.

use std::collections::{HashMap, HashSet};

use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::prelude::{Entity, World};
use bevy_ecs::world::DeferredWorld;

use super::groups::{Groups, Subscriber, SubscriberIndex};
use super::save::should_network_to_native;
use super::{NetId, Networkable};

/// `queueInternal` plus `MaxLength`.
#[derive(Debug, Default)]
pub struct NetworkQueue {
    slots: Vec<Option<NetId>>,
    free: Vec<usize>,
    index: HashMap<NetId, usize>,
    max_length: usize,
}

impl NetworkQueue {
    /// `Length`.
    pub fn len(&self) -> usize {
        self.index.len()
    }

    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    pub fn contains(&self, id: &NetId) -> bool {
        self.index.contains_key(id)
    }

    /// port: BasePlayer.NetworkQueueList.Add(BaseNetworkable)
    #[crate::probe::hit]
    pub fn add(&mut self, id: NetId) {
        if !self.contains(&id) {
            let slot = match self.free.pop() {
                Some(i) => {
                    self.slots[i] = Some(id);
                    i
                }
                None => {
                    self.slots.push(Some(id));
                    self.slots.len() - 1
                }
            };
            self.index.insert(id, slot);
        }
        self.max_length = self.max_length.max(self.len());
    }

    /// Enumeration order: slots `0.._lastIndex`, skipping freed ones.
    pub fn iter(&self) -> impl Iterator<Item = NetId> + '_ {
        self.slots.iter().flatten().copied()
    }

    /// `queueInternal.Remove`.
    pub fn remove(&mut self, id: NetId) {
        let Some(i) = self.index.remove(&id) else { return };
        self.slots[i] = None;
        if self.index.is_empty() {
            self.clear();
        } else {
            self.free.push(i);
        }
    }

    fn clear(&mut self) {
        self.slots.clear();
        self.free.clear();
        self.index.clear();
    }

    /// port: BasePlayer.SendEntityUpdates.GatherFromQueue — enumerates the queue, scheduling each
    /// live entity not already scheduled for this player, and stops once more than `batch` were
    /// scheduled (so up to `batch + 1`). Everything enumerated leaves the queue (sent, skipped or
    /// gone); a full pass `Clear`s it instead.
    #[crate::probe::hit]
    pub fn gather(
        &mut self,
        batch: usize,
        scheduled: &mut HashSet<Entity>,
        resolve: impl Fn(NetId) -> Option<Entity>,
    ) -> Vec<Entity> {
        let mut taken = Vec::new();
        let mut found = Vec::new();
        for id in self.iter() {
            taken.push(id);
            let Some(e) = resolve(id) else { continue };
            if scheduled.insert(e) {
                found.push(e);
                if found.len() > batch {
                    break;
                }
            }
        }
        if taken.len() == self.len() {
            self.clear();
            if self.max_length > 2048 {
                self.max_length = 0;
            }
            return found;
        }
        for id in taken {
            self.remove(id);
        }
        found
    }
}

/// `NetworkDirty`'s add hook: SendNetworkUpdate's QueueUpdate at the call, so each viewer's queue
/// holds vanilla's call order (a repeated call keeps the first one's place). Plugins' CanNetworkTo
/// is asked at the flush.
pub fn queue_at_call(mut world: DeferredWorld, ctx: HookContext) {
    if world.contains_resource::<crate::stability::LoadingSave>() {
        return;
    }
    let Some((id, Some(group))) = world.get::<Networkable>(ctx.entity).map(|n| (n.id, n.group)) else { return };
    for v in group_viewers(&world, group) {
        if should_network_to_native(&world, ctx.entity, v)
            && let Some(mut sub) = world.get_mut::<Subscriber>(v)
        {
            sub.update_queue.add(id);
        }
    }
}

/// `net.group.subscribers`' players.
pub(crate) fn group_viewers(world: &World, group: u32) -> Vec<Entity> {
    let (Some(index), Some(groups)) = (world.get_resource::<SubscriberIndex>(), world.get_resource::<Groups>()) else {
        return Vec::new();
    };
    groups.subscribers(group).iter().filter_map(|c| index.0.get(c).copied()).collect()
}

