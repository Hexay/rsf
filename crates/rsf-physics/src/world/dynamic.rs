//! Colliders that move: server entities. A uniform XZ hash grid, because entities are small and
//! churn (spawn, move, despawn) far more often than anything would rebuild a tree.

mod bodies;
mod ray;

use std::sync::atomic::{AtomicU64, Ordering};

use rustc_hash::FxHashMap;

use crate::layers::{self, Layer};
use crate::math::Aabb;
use crate::shape::{Collider, Geom};

/// Process-wide, so a stamp never repeats across sets (`clear_dynamics`) or worlds.
static STAMPS: AtomicU64 = AtomicU64::new(1);

pub(crate) fn next_stamp() -> u64 {
    STAMPS.fetch_add(1, Ordering::Relaxed)
}

const CELL: f32 = 16.0;
/// A ray crossing more cells than this is clipped to it — a 64 km ray at 16 m cells.
const MAX_CELLS: usize = 4096;

/// Stable handle to a dynamic collider; stale after removal (the generation no longer matches).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DynamicHandle {
    index: u32,
    generation: u32,
}

struct Slot {
    collider: Collider,
    aabb: Aabb,
    generation: u32,
    /// Insertion order, and whether its bounds changed since: an exact tie's order
    /// (`part_wins_tie`; slot indices are reused, so not the index).
    seq: u64,
    moved: bool,
    /// Its handle in the dynamic pruner, when on a Rigidbody (`insert`).
    body: Option<crate::pruner_aabb::Handle>,
}

type Cell = (i32, i32);

/// One cell's colliders, and how many of them are on each layer: a query whose mask has none of
/// its layers skips the cell (what it would have listed fails the query's filter anyway).
#[derive(Default)]
struct CellList {
    ids: Vec<u32>,
    per_layer: [u32; 32],
    layers: i32,
}

impl CellList {
    fn sees(&self, mask: i32) -> bool {
        self.layers & mask != 0
    }
}

#[derive(Default)]
pub(crate) struct DynamicSet {
    slots: Vec<Option<Slot>>,
    generations: Vec<u32>,
    free: Vec<u32>,
    /// Looked up by cell only, never iterated in an order that matters.
    grid: FxHashMap<Cell, CellList>,
    /// Each cell's last link/unlink (`region_stamp`); kept when the cell empties.
    stamps: FxHashMap<Cell, u64>,
    /// Union of every box ever inserted; bounds a ray's walk. Never shrinks.
    extent: Option<Aabb>,
    live: usize,
    inserted: u64,
    bodies: bodies::Bodies,
}

/// An exact nearest-hit distance tie between two parts (`DynamicSet::tie_order`) of one entity:
/// once both have moved the later-added part wins, before that the earlier. Fitted on vanilla's
/// mortar anchor sweep (docs/physics/PHYSICS.md § Sphere sweeps). Other ties keep the first hit.
pub(crate) fn part_wins_tie(best: Option<(u64, bool)>, hit: Option<(u64, bool)>) -> bool {
    match (best, hit) {
        (Some((b, true)), Some((h, true))) => h > b,
        (Some((b, _)), Some((h, _))) => h < b,
        _ => false,
    }
}

fn cell_of(v: f32) -> i32 {
    (v / CELL).floor() as i32
}

fn cells(aabb: &Aabb) -> impl Iterator<Item = Cell> {
    let (x0, x1, z0, z1) = (
        cell_of(aabb.min.x),
        cell_of(aabb.max.x),
        cell_of(aabb.min.z),
        cell_of(aabb.max.z),
    );
    (z0..=z1).flat_map(move |z| (x0..=x1).map(move |x| (x, z)))
}

impl DynamicSet {
    pub(crate) fn len(&self) -> usize {
        self.live
    }

    /// `body`: the collider is on a Rigidbody (PhysX's dynamic pruner), else Unity's static pruner.
    pub(crate) fn insert(&mut self, collider: Collider, body: bool) -> DynamicHandle {
        let index = match self.free.pop() {
            Some(i) => i,
            None => {
                self.slots.push(None);
                self.generations.push(0);
                (self.slots.len() - 1) as u32
            }
        };
        let generation = self.generations[index as usize];
        let aabb = collider.geom.aabb();
        self.link(index, &aabb, collider.layer);
        let body = body.then(|| self.bodies.add(index, &aabb));
        self.slots[index as usize] = Some(Slot {
            collider,
            aabb,
            generation,
            seq: self.inserted,
            moved: false,
            body,
        });
        self.inserted += 1;
        self.live += 1;
        DynamicHandle { index, generation }
    }

    pub(crate) fn get(&self, handle: DynamicHandle) -> Option<&Collider> {
        self.slot(handle).map(|s| &s.collider)
    }

    fn slot(&self, handle: DynamicHandle) -> Option<&Slot> {
        self.slots
            .get(handle.index as usize)?
            .as_ref()
            .filter(|s| s.generation == handle.generation)
    }

    pub(crate) fn set_geom(&mut self, handle: DynamicHandle, geom: Geom) -> bool {
        let Some((old, layer)) = self.slot(handle).map(|s| (s.aabb, s.collider.layer)) else {
            return false;
        };
        self.unlink(handle.index, &old, layer);
        let aabb = geom.aabb();
        self.link(handle.index, &aabb, layer);
        if let Some(Some(slot)) = self.slots.get_mut(handle.index as usize) {
            slot.collider.geom = geom;
            slot.moved |= aabb != old;
            slot.aabb = aabb;
            if let Some(h) = slot.body {
                self.bodies.mark(h, &aabb);
            }
        }
        true
    }

    pub(crate) fn on_body(&self, handle: DynamicHandle) -> bool {
        self.slot(handle).is_some_and(|s| s.body.is_some())
    }

    pub(crate) fn flush_queries(&self) {
        self.bodies.flush();
    }

    /// The dynamic pruner's step (`Bodies::after_sync`).
    pub(crate) fn after_sync(&mut self) {
        self.bodies.after_sync();
    }

    /// (insertion order, moved since insertion)
    pub(crate) fn tie_order(&self, handle: DynamicHandle) -> Option<(u64, bool)> {
        self.slot(handle).map(|s| (s.seq, s.moved))
    }

    pub(crate) fn remove(&mut self, handle: DynamicHandle) -> Option<Collider> {
        let (aabb, layer) = self.slot(handle).map(|s| (s.aabb, s.collider.layer))?;
        self.unlink(handle.index, &aabb, layer);
        let slot = self.slots[handle.index as usize].take()?;
        if let Some(h) = slot.body {
            self.bodies.remove(h);
        }
        self.generations[handle.index as usize] = handle.generation.wrapping_add(1);
        self.free.push(handle.index);
        self.live -= 1;
        Some(slot.collider)
    }

    fn link(&mut self, index: u32, aabb: &Aabb, layer: Layer) {
        let stamp = next_stamp();
        for c in cells(aabb) {
            self.stamps.insert(c, stamp);
            let list = self.grid.entry(c).or_default();
            list.ids.push(index);
            list.per_layer[usize::from(layer)] += 1;
            list.layers |= layers::bit(layer);
        }
        self.extent = Some(self.extent.map_or(*aabb, |e| e.union(*aabb)));
    }

    fn unlink(&mut self, index: u32, aabb: &Aabb, layer: Layer) {
        let stamp = next_stamp();
        for c in cells(aabb) {
            self.stamps.insert(c, stamp);
            if let Some(list) = self.grid.get_mut(&c) {
                let before = list.ids.len();
                list.ids.retain(|&i| i != index);
                let n = &mut list.per_layer[usize::from(layer)];
                *n -= (before - list.ids.len()) as u32;
                if *n == 0 {
                    list.layers &= !layers::bit(layer);
                }
                if list.ids.is_empty() {
                    self.grid.remove(&c);
                }
            }
        }
    }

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

    fn resolve(
        &self,
        mut ids: Vec<u32>,
        keep: impl Fn(&Aabb) -> bool,
    ) -> Vec<(DynamicHandle, &Collider)> {
        ids.sort_unstable();
        ids.dedup();
        let slot = |i: u32| self.slots[i as usize].as_ref();
        ids.retain(|&i| slot(i).is_some_and(|s| keep(&s.aabb)));
        // Vanilla's scene query: the static pruner, then the dynamic one. TODO(exact): the static
        // pruner's own order (Unity's BVHPruner: b2InsertLeaf 0x1f94630) for entity colliders.
        let statics = ids.iter().filter(|&&i| slot(i).is_some_and(|s| s.body.is_none())).count();
        if statics < ids.len() {
            ids.sort_by_key(|&i| slot(i).is_some_and(|s| s.body.is_some()));
            self.bodies.sort(&mut ids[statics..]);
        }
        ids.into_iter()
            .filter_map(|i| slot(i).map(|s| (DynamicHandle { index: i, generation: s.generation }, &s.collider)))
            .collect()
    }

    pub(crate) fn memory_bytes(&self) -> usize {
        self.slots.capacity() * size_of::<Option<Slot>>()
            + self
                .grid
                .values()
                .map(|v| v.ids.capacity() * 4 + 32)
                .sum::<usize>()
    }
}
