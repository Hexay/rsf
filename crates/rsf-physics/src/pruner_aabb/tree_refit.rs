//! port: AABBTree.markNodeForRefit / refitMarkedNodes / fullRefit and `refitNode` (SqAABBTree.cpp:350-548).
//! Marked nodes refit from the highest index down, so children (always allocated after their parent) go first.

use super::Box3;
use super::tree::{Node, Tree};

/// SSE `minps a, b` per lane: `b` unless `a` is strictly less.
pub(crate) fn vmin(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| if a[k] < b[k] { a[k] } else { b[k] })
}

pub(crate) fn vmax(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| if a[k] > b[k] { a[k] } else { b[k] })
}

/// `SQ_EMPTY_BOUNDS_EXTENTS` (SqBounds.h:74): an emptied leaf's box is (E, −E).
fn empty() -> f32 {
    (0.25f32 * 1e33f32).sqrt()
}

impl Tree {
    /// Marks `node` and its ancestors; stops at one already marked.
    pub(crate) fn mark(&mut self, node: u32) {
        let mut i = node;
        while !self.marked[i as usize] {
            self.marked[i as usize] = true;
            let p = self.parents[i as usize];
            if p == i {
                break;
            }
            i = p;
        }
    }

    pub(crate) fn refit_marked(&mut self, boxes: &[Box3]) {
        for i in (0..self.nodes.len()).rev() {
            if self.marked[i] {
                self.marked[i] = false;
                self.refit_node(i, boxes);
            }
        }
    }

    pub(crate) fn full_refit(&mut self, boxes: &[Box3]) {
        for i in (0..self.nodes.len()).rev() {
            self.refit_node(i, boxes);
        }
    }

    fn refit_node(&mut self, i: usize, boxes: &[Box3]) {
        self.bv[i] = match self.nodes[i] {
            Node::Leaf { nb: 0, .. } => Box3 { min: [empty(); 3], max: [-empty(); 3] },
            Node::Leaf { start, nb } => {
                let prims = &self.indices[start as usize..(start + nb) as usize];
                let first = boxes[prims[0] as usize];
                prims[1..].iter().fold(first, |b, &p| {
                    let c = &boxes[p as usize];
                    Box3 { min: vmin(b.min, c.min), max: vmax(b.max, c.max) }
                })
            }
            Node::Inner { pos } => {
                let (p, n) = (self.bv[pos as usize], self.bv[pos as usize + 1]);
                Box3 { min: vmin(p.min, n.min), max: vmax(p.max, n.max) }
            }
        };
    }
}
