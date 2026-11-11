//! Colliders that move: server entities. A uniform XZ hash grid, because entities are small and
//! churn (spawn, move, despawn) far more often than anything would rebuild a tree.

use rustc_hash::FxHashMap;

use crate::math::{Aabb, Vec3, inverse_dir};
use crate::shape::{Collider, Geom};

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
}

type Cell = (i32, i32);

#[derive(Default)]
pub(crate) struct DynamicSet {
    slots: Vec<Option<Slot>>,
    generations: Vec<u32>,
    free: Vec<u32>,
    /// Looked up by cell only, never iterated in an order that matters.
    grid: FxHashMap<Cell, Vec<u32>>,
    /// Union of every box ever inserted; bounds a ray's walk. Never shrinks.
    extent: Option<Aabb>,
    live: usize,
    inserted: u64,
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

    pub(crate) fn insert(&mut self, collider: Collider) -> DynamicHandle {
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
        self.link(index, &aabb);
        self.slots[index as usize] = Some(Slot {
            collider,
            aabb,
            generation,
            seq: self.inserted,
            moved: false,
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
        let Some(old) = self.slot(handle).map(|s| s.aabb) else {
            return false;
        };
        self.unlink(handle.index, &old);
        let aabb = geom.aabb();
        self.link(handle.index, &aabb);
        if let Some(Some(slot)) = self.slots.get_mut(handle.index as usize) {
            slot.collider.geom = geom;
            slot.moved |= aabb != old;
            slot.aabb = aabb;
        }
        true
    }

    /// (insertion order, moved since insertion)
    pub(crate) fn tie_order(&self, handle: DynamicHandle) -> Option<(u64, bool)> {
        self.slot(handle).map(|s| (s.seq, s.moved))
    }

    pub(crate) fn remove(&mut self, handle: DynamicHandle) -> Option<Collider> {
        let aabb = self.slot(handle)?.aabb;
        self.unlink(handle.index, &aabb);
        let slot = self.slots[handle.index as usize].take()?;
        self.generations[handle.index as usize] = handle.generation.wrapping_add(1);
        self.free.push(handle.index);
        self.live -= 1;
        Some(slot.collider)
    }

    fn link(&mut self, index: u32, aabb: &Aabb) {
        for c in cells(aabb) {
            self.grid.entry(c).or_default().push(index);
        }
        self.extent = Some(self.extent.map_or(*aabb, |e| e.union(*aabb)));
    }

    fn unlink(&mut self, index: u32, aabb: &Aabb) {
        for c in cells(aabb) {
            if let Some(list) = self.grid.get_mut(&c) {
                list.retain(|&i| i != index);
                if list.is_empty() {
                    self.grid.remove(&c);
                }
            }
        }
    }

    /// Live colliders whose cells meet `query`, each once.
    pub(crate) fn near_box(&self, query: &Aabb) -> Vec<(DynamicHandle, &Collider)> {
        let mut ids = Vec::new();
        for c in cells(query) {
            if let Some(list) = self.grid.get(&c) {
                ids.extend_from_slice(list);
            }
        }
        self.resolve(ids, |aabb| aabb.intersects(query))
    }

    /// `f` on each live collider whose box meets `query`, once per cell it shares with it (no
    /// allocation, no order).
    pub(crate) fn for_each_near(&self, query: &Aabb, mut f: impl FnMut(&Collider)) {
        for c in cells(query) {
            for &i in self.grid.get(&c).into_iter().flatten() {
                if let Some(slot) = &self.slots[i as usize]
                    && slot.aabb.intersects(query)
                {
                    f(&slot.collider);
                }
            }
        }
    }

    /// Live colliders in the cells a ray inflated by `inflate` crosses within `max`, each once.
    pub(crate) fn near_ray(
        &self,
        origin: Vec3,
        dir: Vec3,
        max: f32,
        inflate: f32,
    ) -> Vec<(DynamicHandle, &Collider)> {
        let Some(extent) = self.extent.map(|e| e.expand(inflate)) else {
            return Vec::new();
        };
        let inv = inverse_dir(dir);
        let Some(enter) = extent.ray_entry(origin, inv, max) else {
            return Vec::new();
        };
        // Exit of the extent along the ray: the entry of the reversed ray from far away.
        let far = max.min(enter + extent.extent().length() + 1.0);
        let start = origin + dir * enter;
        let ring = (inflate / CELL).ceil() as i32;
        let (mut cx, mut cz) = (cell_of(start.x), cell_of(start.z));
        let axis = |d: f32, p: f32, c: i32| -> (i32, f32, f32) {
            if d > 0.0 {
                (1, (c.saturating_add(1) as f32 * CELL - p) / d, CELL / d)
            } else if d < 0.0 {
                (-1, (c as f32 * CELL - p) / d, -CELL / d)
            } else {
                (0, f32::INFINITY, f32::INFINITY)
            }
        };
        let (sx, mut tx, dtx) = axis(dir.x, start.x, cx);
        let (sz, mut tz, dtz) = axis(dir.z, start.z, cz);
        let span = far - enter;
        let mut ids = Vec::new();
        // Saturating: an entity far out (a client can put one at 1e30) puts the walk at the edge
        // of i32 cell space (tools/fuzz).
        for _ in 0..MAX_CELLS {
            for dz in -ring..=ring {
                for dx in -ring..=ring {
                    if let Some(list) = self.grid.get(&(cx.saturating_add(dx), cz.saturating_add(dz))) {
                        ids.extend_from_slice(list);
                    }
                }
            }
            if tx.min(tz) > span {
                break;
            }
            if tx < tz {
                (cx, tx) = (cx.saturating_add(sx), tx + dtx);
            } else {
                (cz, tz) = (cz.saturating_add(sz), tz + dtz);
            }
        }
        self.resolve(ids, |_| true)
    }

    fn resolve(
        &self,
        mut ids: Vec<u32>,
        keep: impl Fn(&Aabb) -> bool,
    ) -> Vec<(DynamicHandle, &Collider)> {
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter()
            .filter_map(|i| {
                let slot = self.slots[i as usize].as_ref()?;
                keep(&slot.aabb).then_some((
                    DynamicHandle {
                        index: i,
                        generation: slot.generation,
                    },
                    &slot.collider,
                ))
            })
            .collect()
    }

    pub(crate) fn memory_bytes(&self) -> usize {
        self.slots.capacity() * size_of::<Option<Slot>>()
            + self
                .grid
                .values()
                .map(|v| v.capacity() * 4 + 32)
                .sum::<usize>()
    }
}
