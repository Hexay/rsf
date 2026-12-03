//! A trigger's `entityContents` (`HashSet<BaseEntity>`), or a `Dictionary<BaseEntity, T>`, in its
//! iteration order: slots in add order, a removed slot reused by the next add (most recently freed
//! first), all slots dropped when it empties (Mono's referencesource `HashSet.Remove`; HurtEx nulls
//! an emptied `entityInfo` dictionary) [inferred from the BCL source, not probed].

use bevy_ecs::prelude::*;

#[derive(Debug, Clone)]
pub struct Contents<T = f32> {
    /// Occupant and its value (`entityContents`: its `OnEntityEnter` time).
    slots: Vec<Option<(Entity, T)>>,
    free: Vec<usize>,
}

impl<T> Default for Contents<T> {
    fn default() -> Self {
        Self { slots: Vec::new(), free: Vec::new() }
    }
}

impl<T: Copy> Contents<T> {
    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    pub fn contains(&self, e: Entity) -> bool {
        self.iter().any(|(p, _)| p == e)
    }

    /// Occupants with their values, in the set's iteration order.
    pub fn iter(&self) -> impl Iterator<Item = (Entity, T)> + '_ {
        self.slots.iter().flatten().copied()
    }

    /// `Add`: a no-op when present.
    pub fn enter(&mut self, e: Entity, at: T) {
        if self.contains(e) {
            return;
        }
        match self.free.pop() {
            Some(i) => self.slots[i] = Some((e, at)),
            None => self.slots.push(Some((e, at))),
        }
    }

    /// Overwrites a present occupant's value in place.
    pub fn set(&mut self, e: Entity, v: T) {
        if let Some(slot) = self.slots.iter_mut().flatten().find(|(p, _)| *p == e) {
            slot.1 = v;
        }
    }

    /// `Dictionary.Remove` of a dictionary never nulled: freed slots stay listed when it empties.
    pub fn remove(&mut self, e: Entity) {
        if let Some(i) = self.slots.iter().position(|s| s.as_ref().is_some_and(|(p, _)| *p == e)) {
            self.slots[i] = None;
            self.free.push(i);
        }
    }

    /// `Remove` for every occupant `keep` rejects.
    pub fn retain(&mut self, mut keep: impl FnMut(Entity) -> bool) {
        for i in 0..self.slots.len() {
            if self.slots[i].as_ref().is_some_and(|(e, _)| !keep(*e)) {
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
