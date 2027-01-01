//! port: Sq::AABBPruner (SqAABBPruner.cpp, PhysX 4.1.2) with `incrementalRebuild` — Unity's
//! dynamic scene-query pruner (UnityPlayer.so 26139947: PrunerExt::init 0x1f72540 builds
//! `AABBPruner(true)` (ctor 0x1f74490, size 0x220) for the dynamic structure; its overlap
//! 0x1f74db0 walks the main tree, then the bucket pruner (0x1f7ad20) when `mIncrementalRebuild`
//! (+0x1f0) and the core's two trees plus the merged-tree map hold objects, as the source does).
//! The main tree rebuilds over ~`rebuild_rate` build steps (one per simulation step,
//! `SceneQueryManager::afterSync`); objects added meanwhile wait in the bucket's incremental
//! trees. `PrunerExt`'s dirty list (`flush`) batches bound updates as the scene query manager does.

mod core;
mod incremental;
mod incremental_rotate;
mod pool;
mod ray;
mod step;
#[cfg(test)]
mod tests;
mod tree;
mod tree_refit;

use crate::math::Aabb;
use pool::{INVALID, Pool};
pub(crate) use ray::RayTest;
pub use ray::sphere_sweep_box;
use tree::{Build, LIMIT, Tree, TreeMap};

/// `mNewTree`: building progressively, then (from BUILD_NEW_MAPPING) flattened.
enum NewTree {
    Building(Build),
    Built(Tree),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box3 {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl From<Aabb> for Box3 {
    fn from(a: Aabb) -> Self {
        Box3 { min: [a.min.x, a.min.y, a.min.z], max: [a.max.x, a.max.y, a.max.z] }
    }
}

impl Box3 {
    /// PhysX:Sq::inflateBounds (SqBounds.h:57) — the simulation's bounds as the pruner stores them.
    pub fn inflated(self) -> Box3 {
        let e: [f32; 3] = std::array::from_fn(|k| (self.max[k] - self.min[k]) * (0.5 * 0.01));
        Box3 { min: std::array::from_fn(|k| self.min[k] - e[k]), max: std::array::from_fn(|k| self.max[k] + e[k]) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// `AABBPruner::BuildStatus`, in its order (the oracle compares the discriminants).
enum Stage {
    NotStarted,
    Init,
    InProgress,
    NewMapping,
    FullRefit,
    LastFrame,
    Finished,
}

/// A pruner handle (`PrunerHandle`).
pub type Handle = u32;

pub struct AabbPruner {
    pool: Pool,
    tree: Option<Tree>,
    tree_map: TreeMap,
    new_tree: Option<NewTree>,
    nb_cached: u32,
    progress: Stage,
    rebuild_rate: u32,
    adaptive: i32,
    total_work: u32,
    nb_calls: u32,
    needs_new_tree: bool,
    uncommitted: bool,
    /// `mNewTreeFixups`: removals while a new tree builds.
    fixups: Vec<(u32, u32)>,
    /// `mToRefit`: pool indices updated in BUILD_NEW_MAPPING / BUILD_FULL_REFIT (`release` keeps it, as PhysX does).
    to_refit: Vec<u32>,
    bucket: core::Core,
    /// `PrunerExt::mDirtyList` (with its bitmap as `dirty_set`).
    dirty: Vec<Handle>,
    dirty_set: Vec<bool>,
    /// The bounds each dirty handle gets at the flush (PhysX computes them from the pose then).
    dirty_bounds: Vec<Box3>,
}

impl AabbPruner {
    /// `rebuild_rate`: `PxSceneDesc::dynamicTreeRebuildRateHint` (Unity's: 100, rodata 0x15be20),
    /// which the scene passes to `setRebuildRateHint`: the pruner keeps it less 3.
    pub fn new(rebuild_rate: u32) -> AabbPruner {
        let rebuild_rate = rebuild_rate - 3;
        AabbPruner {
            pool: Pool::default(),
            tree: None,
            tree_map: TreeMap::default(),
            new_tree: None,
            nb_cached: 0,
            progress: Stage::NotStarted,
            rebuild_rate,
            adaptive: 0,
            total_work: 0,
            nb_calls: 0,
            needs_new_tree: false,
            uncommitted: false,
            fixups: Vec::new(),
            to_refit: Vec::new(),
            bucket: core::Core::default(),
            dirty: Vec::new(),
            dirty_set: Vec::new(),
            dirty_bounds: Vec::new(),
        }
    }

    pub fn len(&self) -> u32 {
        self.pool.len()
    }

    /// Objects waiting in the bucket's incremental trees.
    pub fn bucket_len(&self) -> usize {
        self.bucket.len()
    }

    /// The oracle's state words (`pruner-order-check`): progress, build calls, total work units,
    /// adaptive term, bucket objects, the main tree's total primitives (-1: none).
    pub fn state(&self) -> [i32; 6] {
        [
            self.progress as i32,
            self.nb_calls as i32,
            self.total_work as i32,
            self.adaptive,
            self.bucket.len() as i32,
            self.tree.as_ref().map_or(-1, |t| t.total_prims as i32),
        ]
    }

    pub fn is_empty(&self) -> bool {
        self.pool.len() == 0
    }

    pub fn payload(&self, h: Handle) -> u64 {
        self.pool.payloads[self.pool.index(h) as usize]
    }

    /// PhysX:SceneQueryManager.addPrunerShape → AABBPruner.addObjects (`bounds` already inflated).
    pub fn add(&mut self, bounds: Box3, payload: u64) -> Handle {
        self.uncommitted = true;
        let h = self.pool.add(bounds, payload);
        if self.tree.is_some() {
            self.needs_new_tree = true;
            self.bucket.add(self.pool.index(h), &self.pool.boxes);
        }
        if self.dirty_set.len() <= h as usize {
            let n = (self.dirty_set.len() * 2).max(1024).max(h as usize + 1);
            self.dirty_set.resize(n, false);
            self.dirty_bounds.resize(n, bounds);
        }
        self.dirty_set[h as usize] = false;
        h
    }

    /// PhysX:SceneQueryManager.markForUpdate → PrunerExt.addToDirtyList; the shape's bounds are
    /// written at the next flush (`set_bounds` here, then `flush`).
    pub fn mark_dirty(&mut self, h: Handle, bounds: Box3) {
        self.dirty_bounds[h as usize] = bounds;
        if !self.dirty_set[h as usize] {
            self.dirty_set[h as usize] = true;
            self.dirty.push(h);
        }
    }

    /// PhysX:SceneQueryManager.removePrunerShape (removeFromDirtyList, then removeObjects)
    pub fn remove(&mut self, h: Handle) {
        if self.dirty_set[h as usize] {
            self.dirty_set[h as usize] = false;
            if let Some(i) = self.dirty.iter().position(|&d| d == h) {
                self.dirty.swap_remove(i);
            }
        }
        self.uncommitted = true;
        let pool_index = self.pool.index(h);
        let last = self.pool.remove(h);
        if let Some(tree) = &mut self.tree {
            self.needs_new_tree = true;
            let node = self.tree_map.get(pool_index);
            if node != INVALID {
                tree.mark(node);
                if pool_index != last {
                    self.bucket.relocate(pool_index, last);
                }
            } else {
                self.bucket.remove(pool_index, last, &self.pool.boxes);
            }
            self.tree_map.invalidate(pool_index, last, tree);
            if self.new_tree.is_some() {
                self.fixups.push((pool_index, last));
            }
        }
        if self.pool.len() == 0 {
            self.release();
            self.uncommitted = true;
        }
    }

    /// PhysX:PrunerExt.flushShapes → AABBPruner.updateObjectsAfterManualBoundsUpdates
    pub fn flush(&mut self) {
        if self.dirty.is_empty() {
            return;
        }
        let dirty = std::mem::take(&mut self.dirty);
        for &h in &dirty {
            self.dirty_set[h as usize] = false;
            let i = self.pool.index(h) as usize;
            self.pool.boxes[i] = self.dirty_bounds[h as usize];
        }
        self.uncommitted = true;
        let Some(tree) = &mut self.tree else { return };
        self.needs_new_tree = true;
        let staged = matches!(self.progress, Stage::NewMapping | Stage::FullRefit);
        for &h in &dirty {
            let pool_index = self.pool.index(h);
            match self.tree_map.get(pool_index) {
                INVALID => {
                    self.bucket.update(pool_index, &self.pool.boxes);
                }
                node => tree.mark(node),
            }
            if staged {
                self.to_refit.push(pool_index);
            }
        }
    }

    /// PhysX:AABBPruner.release
    fn release(&mut self) {
        self.bucket.release();
        self.tree_map.release();
        self.new_tree = None;
        self.tree = None;
        self.nb_cached = 0;
        self.progress = Stage::NotStarted;
        self.fixups.clear();
        self.uncommitted = false;
    }
}
