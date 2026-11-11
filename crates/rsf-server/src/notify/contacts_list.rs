//! `PlayerRelationships.relations`, a `Dictionary<ulong, PlayerRelationshipInfo>` in .NET's
//! enumeration order: slot order, a removed slot reused first by the next add (LIFO free list).

use super::contacts::Relation;

#[derive(Debug, Clone, Default)]
pub struct Relations {
    slots: Vec<Option<Relation>>,
    free: Vec<usize>,
}

impl Relations {
    pub fn iter(&self) -> impl Iterator<Item = &Relation> {
        self.slots.iter().flatten()
    }

    pub fn len(&self) -> usize {
        self.slots.len() - self.free.len()
    }

    pub fn contains(&self, other: u64) -> bool {
        self.iter().any(|r| r.player == other)
    }

    /// The entry for `other`, a new one `Dictionary.Add`ed when missing.
    pub fn get_or_add(&mut self, other: u64) -> &mut Relation {
        let found = self.slots.iter().position(|s| s.as_ref().is_some_and(|r| r.player == other));
        let i = found.unwrap_or_else(|| match self.free.pop() {
            Some(i) => i,
            None => {
                self.slots.push(None);
                self.slots.len() - 1
            }
        });
        self.slots[i].get_or_insert_with(|| Relation { player: other, ..Default::default() })
    }

    /// `Dictionary.Remove`
    pub fn remove(&mut self, other: u64) -> Option<Relation> {
        let i = self.slots.iter().position(|s| s.as_ref().is_some_and(|r| r.player == other))?;
        self.free.push(i);
        self.slots[i].take()
    }
}

impl FromIterator<Relation> for Relations {
    fn from_iter<I: IntoIterator<Item = Relation>>(iter: I) -> Self {
        Self { slots: iter.into_iter().map(Some).collect(), free: Vec::new() }
    }
}
