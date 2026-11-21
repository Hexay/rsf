//! A .NET `Dictionary<K, V>` / `HashSet<K>` in its enumeration order: slot order, a removed slot
//! reused by the next add (last freed first); `Clear` resets the slots.

#[derive(Debug, Clone, PartialEq)]
pub struct Dict<K, V> {
    slots: Vec<Option<(K, V)>>,
    free: Vec<usize>,
}

impl<K, V> Default for Dict<K, V> {
    fn default() -> Self {
        Self { slots: Vec::new(), free: Vec::new() }
    }
}

impl<K: PartialEq, V> Dict<K, V> {
    fn slot(&self, k: &K) -> Option<usize> {
        self.slots.iter().position(|e| e.as_ref().is_some_and(|e| e.0 == *k))
    }

    pub fn get(&self, k: &K) -> Option<&V> {
        self.slot(k).and_then(|i| self.slots[i].as_ref()).map(|e| &e.1)
    }

    pub fn get_mut(&mut self, k: &K) -> Option<&mut V> {
        let i = self.slot(k)?;
        self.slots[i].as_mut().map(|e| &mut e.1)
    }

    /// `TryAdd`: false (and no change) when the key is present.
    pub fn try_add(&mut self, k: K, v: V) -> bool {
        if self.slot(&k).is_some() {
            return false;
        }
        match self.free.pop() {
            Some(i) => self.slots[i] = Some((k, v)),
            None => self.slots.push(Some((k, v))),
        }
        true
    }

    pub fn remove(&mut self, k: &K) -> Option<V> {
        let i = self.slot(k)?;
        self.free.push(i);
        self.slots[i].take().map(|e| e.1)
    }

    pub fn clear(&mut self) {
        self.slots.clear();
        self.free.clear();
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.slots.iter().flatten().map(|e| (&e.0, &e.1))
    }

    pub fn len(&self) -> usize {
        self.slots.len() - self.free.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
