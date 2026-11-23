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

    fn remove(&mut self, id: NetId) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(q: &NetworkQueue) -> Vec<u64> {
        q.iter().map(|id| id.0).collect()
    }

    /// Entity `i` stands for `NetId(i)`.
    fn entities() -> Vec<Entity> {
        let mut w = bevy_ecs::world::World::new();
        (0..10).map(|_| w.spawn_empty().id()).collect()
    }

    #[test]
    fn freed_slots_refill_lifo() {
        let es = entities();
        let mut q = NetworkQueue::default();
        for i in 1..=5 {
            q.add(NetId(i));
        }
        let mut sched = HashSet::new();
        assert_eq!(q.gather(1, &mut sched, |id| Some(es[id.0 as usize])).len(), 2);
        assert_eq!(ids(&q), [3, 4, 5]);
        q.add(NetId(6));
        q.add(NetId(7));
        q.add(NetId(8));
        assert_eq!(ids(&q), [7, 6, 3, 4, 5, 8]);
        q.add(NetId(6));
        assert_eq!(q.len(), 6);
    }

    #[test]
    fn emptied_by_removes_resets_slots() {
        let mut q = NetworkQueue::default();
        q.add(NetId(1));
        q.add(NetId(2));
        q.remove(NetId(1));
        q.remove(NetId(2));
        q.add(NetId(3));
        q.add(NetId(4));
        assert_eq!(ids(&q), [3, 4]);
    }

    #[test]
    fn gone_and_scheduled_entities_leave_uncounted() {
        let mut q = NetworkQueue::default();
        for i in 1..=6 {
            q.add(NetId(i));
        }
        let es = entities();
        let mut sched = HashSet::from([es[2]]);
        let found = q.gather(1, &mut sched, |id| (id.0 != 1).then(|| es[id.0 as usize]));
        assert_eq!(found, [es[3], es[4]]);
        assert_eq!(ids(&q), [5, 6]);
        q.add(NetId(7));
        assert_eq!(ids(&q), [7, 5, 6]);
    }
}
