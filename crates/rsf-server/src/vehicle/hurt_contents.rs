//! A trigger's `entityContents` (`HashSet<BaseEntity>`) in its iteration order: slots in add order,
//! a removed slot reused by the next add (most recently freed first), all slots dropped when it
//! empties (Mono's referencesource `HashSet.Remove` [inferred from the BCL source, not probed]).

use bevy_ecs::prelude::*;

#[derive(Debug, Default, Clone)]
pub struct Contents {
    /// Occupant and its `OnEntityEnter` time.
    slots: Vec<Option<(Entity, f32)>>,
    free: Vec<usize>,
}

impl Contents {
    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    pub fn contains(&self, e: Entity) -> bool {
        self.iter().any(|(p, _)| p == e)
    }

    /// Occupants with their enter times, in the set's iteration order.
    pub fn iter(&self) -> impl Iterator<Item = (Entity, f32)> + '_ {
        self.slots.iter().flatten().copied()
    }

    /// `OnEntityEnter`: a no-op when present.
    pub fn enter(&mut self, e: Entity, at: f32) {
        if self.contains(e) {
            return;
        }
        match self.free.pop() {
            Some(i) => self.slots[i] = Some((e, at)),
            None => self.slots.push(Some((e, at))),
        }
    }

    /// `OnEntityLeave` for every occupant `keep` rejects.
    pub fn retain(&mut self, mut keep: impl FnMut(Entity) -> bool) {
        for i in 0..self.slots.len() {
            if self.slots[i].is_some_and(|(e, _)| !keep(e)) {
                self.slots[i] = None;
                self.free.push(i);
            }
        }
        if self.is_empty() {
            self.slots.clear();
            self.free.clear();
        }
    }
}
