//! The dynamic grid's box lookups.

use super::{DynamicHandle, DynamicSet, cell_of, cells};
use crate::layers;
use crate::math::Aabb;
use crate::shape::Collider;

impl DynamicSet {
    /// Live colliders on a layer of `mask` whose cells meet `query`, each once (others may come
    /// with them).
    pub(crate) fn near_box(&self, query: &Aabb, mask: i32) -> Vec<(DynamicHandle, &Collider)> {
        let mut ids = Vec::new();
        for c in cells(query) {
            if let Some(list) = self.grid.get(&c).filter(|l| l.sees(mask)) {
                ids.extend_from_slice(&list.ids);
            }
        }
        self.resolve(ids, |aabb| aabb.intersects(query))
    }

    /// `f` once on each live collider on a layer of `mask` whose box meets `query` (no
    /// allocation, no order).
    pub(crate) fn for_each_near(&self, query: &Aabb, mask: i32, mut f: impl FnMut(&Collider)) {
        let (x0, z0) = (cell_of(query.min.x), cell_of(query.min.z));
        for c in cells(query) {
            for &i in self.grid.get(&c).filter(|l| l.sees(mask)).into_iter().flat_map(|l| &l.ids) {
                // Visit a collider only in its first cell shared with the query.
                if let Some(slot) = &self.slots[i as usize]
                    && layers::in_mask(mask, slot.collider.layer)
                    && slot.aabb.intersects(query)
                    && c == (cell_of(slot.aabb.min.x).max(x0), cell_of(slot.aabb.min.z).max(z0))
                {
                    f(&slot.collider);
                }
            }
        }
    }

    /// The latest change to any cell `query` covers (0: none ever): equal stamps across two
    /// calls mean no collider that could meet `query` was added, moved or removed in between.
    pub(crate) fn region_stamp(&self, query: &Aabb) -> u64 {
        let (x0, x1, z0, z1) = (cell_of(query.min.x), cell_of(query.max.x), cell_of(query.min.z), cell_of(query.max.z));
        let mut latest = 0;
        for z in z0..=z1 {
            for x in x0..=x1 {
                latest = latest.max(self.stamps.get(&(x, z)).copied().unwrap_or(0));
            }
        }
        latest
    }

    pub(super) fn resolve(
        &self,
        mut ids: Vec<u32>,
        keep: impl Fn(&Aabb) -> bool,
    ) -> Vec<(DynamicHandle, &Collider)> {
        ids.sort_unstable();
        ids.dedup();
        let slot = |i: u32| self.slots[i as usize].as_ref();
        ids.retain(|&i| slot(i).is_some_and(|s| keep(&s.aabb)));
        // Vanilla's scene query: the static pruner, then the dynamic one.
        let statics = ids.iter().filter(|&&i| slot(i).is_some_and(|s| s.body.is_none())).count();
        if statics < ids.len() {
            ids.sort_by_key(|&i| slot(i).is_some_and(|s| s.body.is_some()));
            self.bodies.sort(&mut ids[statics..]);
        }
        // TODO(exact): a box sweep walks by direction (BVHPruner::sweep), not in overlap order.
        if let Some(tree) = &self.tree {
            ids[..statics].sort_by_cached_key(|&i| slot(i).and_then(|s| s.proxy).map(|p| tree.overlap_key(p)));
        }
        ids.into_iter()
            .filter_map(|i| slot(i).map(|s| (DynamicHandle { index: i, generation: s.generation }, &s.collider)))
            .collect()
    }
}
