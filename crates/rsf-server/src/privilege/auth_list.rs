//! `HashSet<ulong>` with .NET's iteration order: entries in slot order, a removed slot reused
//! first by the next add (LIFO free list), so `authorizedPlayers` serializes in vanilla's order.

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuthList {
    slots: Vec<Option<u64>>,
    free: Vec<usize>,
}

impl AuthList {
    pub fn contains(&self, id: u64) -> bool {
        self.slots.contains(&Some(id))
    }

    /// `HashSet.Add`: `false` when already present.
    pub fn add(&mut self, id: u64) -> bool {
        if self.contains(id) {
            return false;
        }
        match self.free.pop() {
            Some(i) => self.slots[i] = Some(id),
            None => self.slots.push(Some(id)),
        }
        true
    }

    /// `HashSet.Remove`
    pub fn remove(&mut self, id: u64) -> bool {
        let Some(i) = self.slots.iter().position(|s| *s == Some(id)) else {
            return false;
        };
        self.slots[i] = None;
        self.free.push(i);
        true
    }

    /// `HashSet.Clear`
    pub fn clear(&mut self) {
        self.slots.clear();
        self.free.clear();
    }

    pub fn len(&self) -> usize {
        self.slots.len() - self.free.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Enumeration order.
    pub fn iter(&self) -> impl Iterator<Item = u64> + '_ {
        self.slots.iter().filter_map(|s| *s)
    }
}
