//! port: AABBPruner.buildStep / prepareBuild / commit / fullRebuildAABBTree, and the overlap order.

use super::{AabbPruner, Build, LIMIT, Stage};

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
                let n = self.new_tree.as_ref().map_or(0, Build::primitives);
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
                if !self.new_tree.as_mut().is_some_and(|b| b.step(limit)) {
                    self.progress = Stage::NewMapping;
                }
            }
            // PhysX applies the fixups recorded so far to the new tree here and the rest at the
            // commit; `commit` applies all of them in order to a map built from the same tree,
            // which leaves the same leaves. FULL_REFIT only fixes boxes.
            Stage::NewMapping => {
                self.nb_calls += 1;
                self.progress = Stage::FullRefit;
            }
            Stage::FullRefit => {
                self.nb_calls += 1;
                self.progress = Stage::LastFrame;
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
        self.new_tree = Some(Build::new(self.pool.live_boxes().to_vec()));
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
            return;
        }
        let Some(build) = self.new_tree.take() else { return };
        self.progress = Stage::NotStarted;
        if self.nb_calls > self.rebuild_rate {
            self.adaptive += 1;
        } else if self.nb_calls < self.rebuild_rate {
            self.adaptive -= 1;
        }
        let mut tree = build.finish();
        self.tree_map.init(self.pool.len().max(self.nb_cached), &tree);
        for (removed, relocated) in std::mem::take(&mut self.fixups) {
            self.tree_map.invalidate(removed, relocated, &mut tree);
        }
        self.tree = Some(tree);
        self.bucket.remove_marked();
        self.needs_new_tree = self.bucket.len() > 0;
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
