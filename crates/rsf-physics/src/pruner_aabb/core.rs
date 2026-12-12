//! port: Sq::IncrementalAABBPrunerCore (SqIncrementalAABBPrunerCore.cpp) — two incremental trees,
//! one per rebuild timestamp — as ExtendedBucketPruner wraps it (USE_INCREMENTAL_PRUNER 1). The
//! extended pruner's merged trees only hold PxPruningStructure objects, which Unity never adds.

use rustc_hash::FxHashMap;

use super::Box3;
use super::incremental::ITree;

#[derive(Default)]
struct CoreTree {
    tree: ITree,
    /// Pool index → leaf (only looked up and counted, never iterated).
    mapping: FxHashMap<u32, u32>,
}

pub(crate) struct Core {
    trees: [CoreTree; 2],
    current: usize,
    last: usize,
    changed: Vec<u32>,
}

impl Default for Core {
    fn default() -> Self {
        Core { trees: Default::default(), current: 1, last: 0, changed: Vec::new() }
    }
}

impl Core {
    pub(crate) fn len(&self) -> usize {
        self.trees[0].mapping.len() + self.trees[1].mapping.len()
    }

    /// PhysX:IncrementalAABBPrunerCore.release
    pub(crate) fn release(&mut self) {
        *self = Core::default();
    }

    /// PhysX:IncrementalAABBPrunerCore.timeStampChange
    pub(crate) fn time_stamp_change(&mut self) {
        self.last = (self.last + 1) % 2;
        self.current = (self.current + 1) % 2;
    }

    /// PhysX:IncrementalAABBPrunerCore.addObject
    pub(crate) fn add(&mut self, pool_index: u32, boxes: &[Box3]) {
        self.changed.clear();
        let t = &mut self.trees[self.current];
        let node = t.tree.insert(pool_index, boxes, &mut self.changed);
        update_mapping(t, &self.changed, pool_index, node);
    }

    /// PhysX:IncrementalAABBPrunerCore.removeObject
    pub(crate) fn remove(&mut self, pool_index: u32, relocated: u32, boxes: &[Box3]) -> bool {
        let ti = if self.trees[self.last].mapping.contains_key(&pool_index) { self.last } else { self.current };
        let Some(node) = self.trees[ti].mapping.remove(&pool_index) else { return false };
        let t = &mut self.trees[ti];
        if let Some(n) = t.tree.remove(node, pool_index, boxes)
            && t.tree.is_leaf(n)
        {
            let blk = *t.tree.block(n);
            for &i in &blk.idx[..blk.nb as usize] {
                t.mapping.insert(i, n);
            }
        }
        if pool_index != relocated {
            self.relocate(pool_index, relocated);
        }
        true
    }

    /// PhysX:IncrementalAABBPrunerCore.swapIndex (and removeObject's tail)
    pub(crate) fn relocate(&mut self, pool_index: u32, relocated: u32) {
        let ti = if self.trees[self.current].mapping.contains_key(&relocated) { self.current } else { self.last };
        let t = &mut self.trees[ti];
        if let Some(node) = t.mapping.remove(&relocated) {
            t.mapping.insert(pool_index, node);
            t.tree.fixup(node, relocated, pool_index);
        }
    }

    /// PhysX:IncrementalAABBPrunerCore.updateObject
    pub(crate) fn update(&mut self, pool_index: u32, boxes: &[Box3]) -> bool {
        let ti = if self.trees[self.last].mapping.contains_key(&pool_index) { self.last } else { self.current };
        let Some(&entry) = self.trees[ti].mapping.get(&pool_index) else { return false };
        self.changed.clear();
        let t = &mut self.trees[ti];
        let node = t.tree.update_fast(entry, pool_index, boxes, &mut self.changed);
        if !self.changed.is_empty() || node != Some(entry) {
            update_mapping(t, &self.changed, pool_index, node);
        }
        true
    }

    /// PhysX:IncrementalAABBPrunerCore.removeMarkedObjects — empties the last tree.
    pub(crate) fn remove_marked(&mut self) {
        let t = &mut self.trees[self.last];
        if t.tree.root.is_some() {
            t.mapping.clear();
            t.tree.release();
        }
    }

    pub(crate) fn trees(&self) -> [&ITree; 2] {
        [&self.trees[0].tree, &self.trees[1].tree]
    }

    /// PhysX:IncrementalAABBPrunerCore.overlap's order: tree 0, then tree 1.
    pub(crate) fn visit(&self, f: &mut impl FnMut(u32)) {
        for t in &self.trees {
            t.tree.visit(f);
        }
    }
}

/// PhysX:IncrementalAABBPrunerCore.updateMapping
fn update_mapping(t: &mut CoreTree, changed: &[u32], pool_index: u32, node: Option<u32>) {
    if changed.is_empty() {
        if let Some(n) = node {
            t.mapping.insert(pool_index, n);
        }
        return;
    }
    let leaves = node.filter(|&n| t.tree.is_leaf(n)).into_iter().chain(changed.iter().copied());
    for n in leaves.collect::<Vec<_>>() {
        let blk = *t.tree.block(n);
        for &i in &blk.idx[..blk.nb as usize] {
            t.mapping.insert(i, n);
        }
    }
}
