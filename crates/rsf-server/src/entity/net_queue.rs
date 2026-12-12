//! `BasePlayer.NetworkQueueList`: a `HashSet<BaseNetworkable>` whose enumeration order is its
//! slot order (Unity's System.Core HashSet): `Remove` pushes the slot onto a LIFO free list, an
//! add refills the last freed slot else appends, and emptying it (or `Clear`) drops every slot.
//! The hash only picks buckets, so the order needs no instance ids.

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::Entity;

use super::NetId;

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

