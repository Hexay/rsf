//! port: AABBPruner.buildStep / prepareBuild / commit / fullRebuildAABBTree, and the overlap order.

use super::{AabbPruner, Build, LIMIT, NewTree, Stage, TreeMap};

/// PhysX:Ps::ilog2
fn ilog2(mut n: u32) -> u32 {
    for i in 0..32 {
        n >>= 1;
        if n == 0 {
            return i;
        }
    }
    0
}

impl AabbPruner {
    /// PhysX:SceneQueryManager.afterSync (eBUILD_ENABLED_COMMIT_ENABLED), this pruner's part: the
    /// dirty list, one build step, the commit. Once per simulation step.
    pub fn after_sync(&mut self) {
        self.flush();
        self.build_step();
        self.commit();
    }

    /// PhysX:SceneQueryManager.flushUpdates, this pruner's part: before a query.
    pub fn flush_updates(&mut self) {
        self.flush();
        self.commit();
    }

    /// PhysX:AABBPruner.buildStep(synchronousCall = true)
    fn build_step(&mut self) {
        if !self.needs_new_tree {
            return;
        }
        match self.progress {
            Stage::NotStarted => {
                if !self.prepare_build() {
                    return;
                }
            }
            Stage::Init => {
                self.progress = Stage::InProgress;
                self.nb_calls = 0;
                let n = match &self.new_tree {
                    Some(NewTree::Building(b)) => b.primitives(),
                    _ => 0,
                };
                let estimated = ilog2(n) * n;
                let old = self.tree.as_ref().map_or(0, |t| t.total_prims);
                if estimated <= old << 1 && estimated >= old >> 1 {
                    self.total_work = old;
                } else {
                    self.adaptive = 0;
                    self.total_work = estimated;
                }
                let total = self.total_work.wrapping_add((self.adaptive as u32).wrapping_mul(n)) as i32;
                self.total_work = total.max(0) as u32;
            }
            Stage::InProgress => {
                self.nb_calls += 1;
                let limit = 1 + self.total_work / self.rebuild_rate;
                if let Some(NewTree::Building(b)) = &mut self.new_tree
                    && !b.step(limit)
                {
                    let Some(NewTree::Building(b)) = self.new_tree.take() else { unreachable!() };
                    self.new_tree = Some(NewTree::Built(b.finish()));
                    self.progress = Stage::NewMapping;
                }
            }
            // The fixups so far go into the new tree before its full refit; later ones at the commit.
            Stage::NewMapping => {
                self.nb_calls += 1;
                self.progress = Stage::FullRefit;
                if let Some(NewTree::Built(t)) = &mut self.new_tree
                    && !self.fixups.is_empty()
                {
                    let mut map = TreeMap::default();
                    map.init(self.pool.len().max(self.nb_cached), t);
                    for (removed, relocated) in self.fixups.drain(..) {
                        map.invalidate(removed, relocated, t);
                    }
                }
            }
            Stage::FullRefit => {
                self.nb_calls += 1;
                self.progress = Stage::LastFrame;
                if let Some(NewTree::Built(t)) = &mut self.new_tree {
                    t.full_refit(&self.pool.boxes);
                }
            }
            Stage::LastFrame => self.progress = Stage::Finished,
            Stage::Finished => {}
        }
        self.uncommitted = true;
    }

    /// PhysX:AABBPruner.prepareBuild — snapshots the pool's boxes; later adds get the next stamp.
    fn prepare_build(&mut self) -> bool {
        let n = self.pool.len();
        if n == 0 {
            return false;
        }
        self.nb_cached = n;
        self.new_tree = Some(NewTree::Building(Build::new(self.pool.live_boxes().to_vec())));
        self.bucket.time_stamp_change();
        self.progress = Stage::Init;
        true
    }

    /// PhysX:AABBPruner.commit
    fn commit(&mut self) {
        if !self.uncommitted && self.progress != Stage::Finished {
            return;
        }
        self.uncommitted = false;
        if self.tree.is_none() {
            self.full_rebuild();
            return;
        }
        if self.progress != Stage::Finished {
            self.refit_updated_and_removed();
            return;
        }
        let Some(NewTree::Built(mut tree)) = self.new_tree.take() else { return };
        self.progress = Stage::NotStarted;
        if self.nb_calls > self.rebuild_rate {
            self.adaptive += 1;
        } else if self.nb_calls < self.rebuild_rate {
            self.adaptive -= 1;
        }
        self.tree_map.init(self.pool.len().max(self.nb_cached), &tree);
        for (removed, relocated) in std::mem::take(&mut self.fixups) {
            let node = self.tree_map.get(removed);
            if node != super::INVALID {
                tree.mark(node);
            }
            self.tree_map.invalidate(removed, relocated, &mut tree);
        }
        for pool_index in std::mem::take(&mut self.to_refit) {
            let node = self.tree_map.get(pool_index);
            if node != super::INVALID {
                tree.mark(node);
            }
        }
        self.tree = Some(tree);
        self.refit_updated_and_removed();
        self.bucket.remove_marked();
        self.needs_new_tree = self.bucket.len() > 0;
    }

    /// PhysX:AABBPruner.refitUpdatedAndRemoved (the bucket's part refits merged trees only: none here).
    fn refit_updated_and_removed(&mut self) {
        if self.pool.len() == 0 {
            return;
        }
        if let Some(t) = &mut self.tree {
            t.refit_marked(&self.pool.boxes);
        }
    }

    /// PhysX:AABBPruner.fullRebuildAABBTree
    fn full_rebuild(&mut self) {
        self.tree = None;
        let n = self.pool.len();
        if n == 0 {
            return;
        }
        let tree = Build::new(self.pool.live_boxes().to_vec()).run();
        self.tree_map.init(n.max(self.nb_cached), &tree);
        self.tree = Some(tree);
    }

    /// The order an overlap reports this pruner's objects in (every object, payloads): the main
    /// tree (`AABBTreeOverlap`), then the bucket's incremental trees. Call after `flush_updates`.
    pub fn visit(&self, mut f: impl FnMut(u64)) {
        let payloads = &self.pool.payloads;
        if let Some(t) = &self.tree {
            t.visit(|i| f(payloads[i as usize]));
        }
        self.bucket.visit(&mut |i| f(payloads[i as usize]));
    }
}

const _: () = assert!(LIMIT == 4);
