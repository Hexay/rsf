//! The graph's nodes by net id ([`Nodes`]): reads deref to the map; inserts and removes keep a
//! per-`Kind`-variant index, and every mutable access is recorded for [`Nodes::take_touched`].
//! A node's `Kind` variant is fixed at insert (no code reassigns `kind`).

use std::collections::{BTreeMap, BTreeSet};
use std::mem::Discriminant;
use std::ops::Deref;

use crate::kind::Kind;
use crate::node::Node;

#[derive(Debug, Default)]
pub struct Nodes {
    map: BTreeMap<u64, Node>,
    /// Per variant: a sample kind (the variant tests read it, not the map) and the ids.
    by_kind: Vec<(Discriminant<Kind>, Kind, BTreeSet<u64>)>,
    touched: Vec<u64>,
    all_touched: bool,
}

impl Deref for Nodes {
    type Target = BTreeMap<u64, Node>;
    fn deref(&self) -> &Self::Target {
        &self.map
    }
}

impl Nodes {
    pub fn insert(&mut self, id: u64, node: Node) -> Option<Node> {
        let d = std::mem::discriminant(&node.kind);
        let old = self.remove(&id);
        match self.by_kind.iter_mut().find(|b| b.0 == d) {
            Some(b) => {
                b.2.insert(id);
            }
            None => self.by_kind.push((d, node.kind.clone(), BTreeSet::from([id]))),
        }
        self.map.insert(id, node);
        self.touch(id);
        old
    }

    pub fn remove(&mut self, id: &u64) -> Option<Node> {
        let node = self.map.remove(id)?;
        let d = std::mem::discriminant(&node.kind);
        if let Some(k) = self.by_kind.iter().position(|b| b.0 == d) {
            self.by_kind[k].2.remove(id);
            if self.by_kind[k].2.is_empty() {
                self.by_kind.swap_remove(k);
            }
        }
        Some(node)
    }

    pub fn get_mut(&mut self, id: &u64) -> Option<&mut Node> {
        if self.touched.len() > 4 * self.map.len() + 1024 {
            self.touched.sort_unstable();
            self.touched.dedup();
        }
        let n = self.map.get_mut(id)?;
        self.touched.push(*id);
        Some(n)
    }

    pub fn values_mut(&mut self) -> std::collections::btree_map::ValuesMut<'_, u64, Node> {
        self.all_touched = true;
        self.map.values_mut()
    }

    pub fn iter_mut(&mut self) -> std::collections::btree_map::IterMut<'_, u64, Node> {
        self.all_touched = true;
        self.map.iter_mut()
    }

    /// Records `id` for the next [`Nodes::take_touched`] as if it was borrowed mutably.
    pub fn touch(&mut self, id: u64) {
        self.touched.push(id);
    }

    /// The ids mutably borrowed (or inserted, or [`Nodes::touch`]ed) since the last call that
    /// still exist, in id order.
    pub fn take_touched(&mut self) -> Vec<u64> {
        if std::mem::take(&mut self.all_touched) {
            self.touched.clear();
            return self.map.keys().copied().collect();
        }
        let mut ids = std::mem::take(&mut self.touched);
        ids.sort_unstable();
        ids.dedup();
        ids.retain(|id| self.map.contains_key(id));
        ids
    }

    /// The ids of the nodes whose `Kind` variant `variant` accepts, in id order. `variant` must
    /// test the variant alone: it sees one sample kind of each variant.
    pub fn ids_of(&self, variant: impl Fn(&Kind) -> bool) -> Vec<u64> {
        let mut hits = self.by_kind.iter().filter(|b| variant(&b.1));
        let Some(first) = hits.next() else { return Vec::new() };
        let mut ids: Vec<u64> = first.2.iter().copied().collect();
        let more = hits.fold(false, |_, b| {
            ids.extend(&b.2);
            true
        });
        if more {
            ids.sort_unstable();
        }
        ids
    }

    /// [`Nodes::ids_of`]'s nodes.
    pub fn of(&self, variant: impl Fn(&Kind) -> bool) -> impl Iterator<Item = &Node> {
        self.ids_of(variant).into_iter().map(|id| &self.map[&id])
    }

    /// Whether any node's `Kind` variant `variant` accepts (see [`Nodes::ids_of`]).
    pub fn any_of(&self, variant: impl Fn(&Kind) -> bool) -> bool {
        self.by_kind.iter().any(|b| variant(&b.1))
    }
}
