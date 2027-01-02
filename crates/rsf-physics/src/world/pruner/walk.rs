//! port: Sq::BVHPruner::sweep / raycast (UnityPlayer.so 26139947 0x1f91e00 / 0x1f92450): a stack
//! DFS; a node passes when the query's segment box overlaps its box grown by the query's extents
//! and the segment's cross-product test holds (lane-wise SSE f32, lane 3 zero). With both
//! children passing, child1 goes first when `dot(c2 − c1, dir) > 0`; the other is pushed and
//! re-tested against the shrunk distance when popped.

use super::{Leaf, StaticTree};
use crate::pruner_b2::{B2Node, NULL};
use crate::math::Vec3;

type V = [f32; 3];

fn a(v: Vec3) -> V {
    [v.x, v.y, v.z]
}

fn lanes(f: impl Fn(usize) -> f32) -> V {
    [f(0), f(1), f(2)]
}

/// The query: centre, extents, unit direction and its abs, the segment's box.
struct Query {
    c: V,
    e: V,
    d: V,
    ad: V,
    lo: V,
    hi: V,
}

impl Query {
    fn new(c: V, e: V, d: V, dist: f32) -> Query {
        let mut q = Query { c, e, d, ad: lanes(|i| d[i].abs()), lo: c, hi: c };
        q.reach(dist);
        q
    }

    fn reach(&mut self, dist: f32) {
        let p1 = if dist < f32::MAX {
            lanes(|i| self.d[i] * dist + self.c[i])
        } else {
            lanes(|i| match self.d[i] {
                0.0 => self.c[i],
                x if x >= 0.0 => f32::MAX,
                _ => -f32::MAX,
            })
        };
        self.lo = lanes(|i| self.c[i].min(p1[i]));
        self.hi = lanes(|i| self.c[i].max(p1[i]));
    }

    /// The node box grown by the query extents, (min, max), if the segment passes it.
    #[inline]
    fn test(&self, n: &B2Node) -> Option<(V, V)> {
        let m = lanes(|i| n.min[i] - self.e[i]);
        let mx = lanes(|i| n.max[i] + self.e[i]);
        // one branch for the three axes: which one a node misses on is no pattern to predict
        if !(0..3).fold(true, |met, i| met & (self.lo[i] <= mx[i]) & (m[i] <= self.hi[i])) {
            return None;
        }
        let ext = lanes(|i| (mx[i] - m[i]) * 0.5 + self.e[i]);
        let dd = lanes(|i| self.c[i] - (m[i] + mx[i]) * 0.5);
        let crosses = |i: usize| {
            let j = (i + 1) % 3;
            let cross = dd[j] * self.d[i] - self.d[j] * dd[i];
            cross.abs() <= ext[j] * self.ad[i] + self.ad[j] * ext[i]
        };
        (0..3).fold(true, |met, i| met & crosses(i)).then_some((m, mx))
    }
}

/// `dot(c2 − c1, dir) > 0` as the SSE horizontal add sums it: `(x + z) + y`.
fn child1_first(q: &Query, b1: (V, V), b2: (V, V)) -> bool {
    let c = |(m, mx): (V, V)| lanes(|i| (m[i] + mx[i]) * 0.5);
    let (c1, c2) = (c(b1), c(b2));
    let p = lanes(|i| (c2[i] - c1[i]) * q.d[i]);
    (p[0] + p[2]) + p[1] > 0.0
}

/// The query bounds' centre and extents.
fn center_extents(lo: V, hi: V) -> (V, V) {
    (lanes(|i| (lo[i] + hi[i]) * 0.5), lanes(|i| (hi[i] - lo[i]) * 0.5))
}

/// Passes over no node, not even a capture leaf we hold nothing for.
const EVERY_LEAF: fn(&B2Node) -> bool = |_| true;

impl StaticTree {
    /// Visits the leaves on `mask`'s layers a sphere of `radius` swept from `origin` along unit `dir` may touch, in
    /// vanilla's order. `leaf` gets each leaf and returns the shrunk distance (or `None`).
    /// `radius` 0 is a raycast. The sweep's box is the sphere's `computeBounds` × 1.01 (ShapeData).
    pub(crate) fn walk(&self, mask: i32, origin: Vec3, dir: Vec3, radius: f32, dist: f32, mut leaf: impl FnMut(Leaf) -> Option<f32>) {
        let origin = a(origin);
        let (c, e) = if radius == 0.0 {
            (origin, [0.0; 3])
        } else {
            let r = radius * 1.01;
            center_extents(lanes(|i| origin[i] - r), lanes(|i| origin[i] + r))
        };
        self.walk_query(Query::new(c, e, a(dir), dist), dist, |n| n.layers & mask != 0, |_, l| leaf(l));
    }

    /// `BVHPruner::sweep` of the query bounds `lo`..`hi`; `leaf` also gets the node index.
    pub fn walk_box(&self, lo: V, hi: V, dir: V, dist: f32, leaf: impl FnMut(u32, Leaf) -> Option<f32>) {
        let (c, e) = center_extents(lo, hi);
        self.walk_query(Query::new(c, e, dir, dist), dist, EVERY_LEAF, leaf);
    }

    /// `BVHPruner::raycast`.
    pub fn walk_ray(&self, origin: V, dir: V, dist: f32, leaf: impl FnMut(u32, Leaf) -> Option<f32>) {
        self.walk_query(Query::new(origin, [0.0; 3], dir, dist), dist, EVERY_LEAF, leaf);
    }

    /// A walk's pending nodes: at most one a level.
    fn stack<T>(&self) -> Vec<T> {
        Vec::with_capacity(usize::from(self.tree.nodes[self.tree.root as usize].height) + 1)
    }

    /// Sq::BVHPruner::overlap (UnityPlayer.so 0x1f90f10): stack DFS: a passing node descends into child1 with
    /// child2 pushed (tested when popped), a passing leaf reports and the walk pops; `leaf` returns
    /// `true` to stop. Only the leaves on `mask`'s layers.
    pub(crate) fn walk_overlap(&self, mask: i32, test: &super::NodeTest, mut leaf: impl FnMut(Leaf) -> bool) {
        if self.tree.root == NULL {
            return;
        }
        let nodes = &self.tree.nodes;
        let mut stack: Vec<i32> = self.stack();
        stack.push(self.tree.root);
        while let Some(mut i) = stack.pop() {
            loop {
                let n = &nodes[i as usize];
                if n.layers & mask == 0 || !test.meets(&super::node_box(n)) {
                    break;
                }
                if n.is_leaf() {
                    if leaf(self.leaves[i as usize]) {
                        return;
                    }
                    break;
                }
                stack.push(n.c2);
                i = n.c1;
            }
        }
    }

    /// The order of BVHPruner::overlap (UnityPlayer.so 26139947 0x1f90f10): a stack DFS that takes
    /// child1 and pushes child2, reporting every leaf it reaches. A node holds its leaves' boxes, so every
    /// leaf a query meets is reached; their order is the preorder this key sorts by (child1 = false).
    pub(crate) fn overlap_key(&self, leaf: i32) -> Vec<bool> {
        let nodes = &self.tree.nodes;
        let mut key = Vec::new();
        let mut i = leaf;
        while nodes[i as usize].parent != NULL {
            let p = nodes[i as usize].parent;
            key.push(nodes[p as usize].c2 == i);
            i = p;
        }
        key.reverse();
        key
    }

    /// Passing over the nodes `open` refuses: a leaf that can't shorten the query leaves no trace in the others' order.
    fn walk_query(&self, mut q: Query, mut dist: f32, open: impl Fn(&B2Node) -> bool, mut leaf: impl FnMut(u32, Leaf) -> Option<f32>) {
        if self.tree.root == NULL {
            return;
        }
        let nodes = &self.tree.nodes;
        let mut stack: Vec<u32> = self.stack();
        stack.push(self.tree.root as u32);
        while let Some(mut i) = stack.pop() {
            if !open(&nodes[i as usize]) || q.test(&nodes[i as usize]).is_none() {
                continue;
            }
            loop {
                let n = &nodes[i as usize];
                if n.is_leaf() {
                    if let Some(d) = leaf(i, self.leaves[i as usize])
                        && d < dist
                    {
                        dist = d;
                        q.reach(d);
                    }
                    break;
                }
                let (c1, c2) = (n.c1 as u32, n.c2 as u32);
                let (n1, n2) = (&nodes[c1 as usize], &nodes[c2 as usize]);
                let met = |n: &B2Node| q.test(n).filter(|_| open(n));
                i = match (met(n1), met(n2)) {
                    (Some(b1), Some(b2)) => {
                        let first = child1_first(&q, b1, b2);
                        stack.push(if first { c2 } else { c1 });
                        if first { c1 } else { c2 }
                    }
                    (Some(_), None) => c1,
                    (None, Some(_)) => c2,
                    (None, None) => break,
                };
            }
        }
    }
}
