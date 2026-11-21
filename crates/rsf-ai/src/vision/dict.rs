//! `Dictionary<BaseEntity, V>` in .NET enumeration order (the sense memory, allies, noises).

/// A `Dictionary<BaseEntity, V>` in its enumeration order: slot order, a removed slot reused by
/// the next add (last freed first).
#[derive(Debug, Clone, PartialEq)]
pub struct Dict<V> {
    slots: Vec<Option<(u64, V)>>,
    free: Vec<usize>,
}

impl<V> Default for Dict<V> {
    fn default() -> Self {
        Self { slots: Vec::new(), free: Vec::new() }
    }
}

impl<V> Dict<V> {
    pub fn get(&self, k: u64) -> Option<&V> {
        self.slots.iter().flatten().find(|e| e.0 == k).map(|e| &e.1)
    }

    pub fn get_mut(&mut self, k: u64) -> Option<&mut V> {
        self.slots.iter_mut().flatten().find(|e| e.0 == k).map(|e| &mut e.1)
    }

    pub fn contains(&self, k: u64) -> bool {
        self.get(k).is_some()
    }

    /// `Add`/`[k] =`: overwrites in place, else takes the last freed slot.
    pub fn insert(&mut self, k: u64, v: V) {
        if let Some(e) = self.get_mut(k) {
            *e = v;
        } else if let Some(i) = self.free.pop() {
            self.slots[i] = Some((k, v));
        } else {
            self.slots.push(Some((k, v)));
        }
    }

    pub fn remove(&mut self, k: u64) -> Option<V> {
        let i = self.slots.iter().position(|e| e.as_ref().is_some_and(|e| e.0 == k))?;
        self.free.push(i);
        self.slots[i].take().map(|e| e.1)
    }

    pub fn keys(&self) -> Vec<u64> {
        self.slots.iter().flatten().map(|e| e.0).collect()
    }

    pub fn iter(&self) -> impl Iterator<Item = (u64, &V)> {
        self.slots.iter().flatten().map(|e| (e.0, &e.1))
    }

    pub fn len(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
