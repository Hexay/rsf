//! port: AABBPruner.raycast / sweep (SqAABBPruner.cpp:324-356): `AABBTreeRaycast` (GuAABBTreeQuery.h:126-245)
//! over the main tree, then the bucket core's two incremental trees (IncrementalAABBPrunerCore.raycast/sweep),
//! with `Gu::RayAABBTest` (GuBVHTestsSIMD.h:47-100). Everything is in "times two" space: node centre = max + min,
//! extents = max − min, the test's origin, direction and inflation doubled. Lane-wise f32 as SSE2 does it.

use super::incremental::ITree;
use super::tree::{Node, Tree};
use super::{AabbPruner, Box3};

type V = [f32; 3];

fn lanes(f: impl Fn(usize) -> f32) -> V {
    std::array::from_fn(f)
}

fn yzx(a: V) -> V {
    [a[1], a[2], a[0]]
}

fn vmin(a: V, b: V) -> V {
    super::tree_refit::vmin(a, b)
}

fn vmax(a: V, b: V) -> V {
    super::tree_refit::vmax(a, b)
}

/// `V3Abs`: `max(a, −a)`.
fn vabs(a: V) -> V {
    vmax(a, lanes(|k| -a[k]))
}

pub(crate) struct RayTest {
    o: V,
    d: V,
    d_yzx: V,
    inflation: V,
    ad: V,
    ad_yzx: V,
    lo: V,
    hi: V,
    inflate: bool,
}

impl RayTest {
    pub(crate) fn new(origin: V, dir: V, max: f32, inflation: V, inflate: bool) -> RayTest {
        let (o, d) = (lanes(|k| origin[k] * 2.0), lanes(|k| dir[k] * 2.0));
        let ext = if max >= f32::MAX {
            lanes(|k| if d[k] == 0.0 { o[k] } else if d[k] >= 0.0 { f32::MAX } else { -f32::MAX })
        } else {
            lanes(|k| o[k] + d[k] * max)
        };
        let ad = vabs(d);
        RayTest { o, d, d_yzx: yzx(d), inflation: lanes(|k| inflation[k] * 2.0), ad, ad_yzx: yzx(ad), lo: vmin(o, ext), hi: vmax(o, ext), inflate }
    }

    fn set_distance(&mut self, dist: f32) {
        let ext = lanes(|k| self.d[k] * dist + self.o[k]);
        (self.lo, self.hi) = (vmin(self.o, ext), vmax(self.o, ext));
    }

    fn check(&self, c: V, e: V) -> bool {
        let ie = if self.inflate { lanes(|k| e[k] + self.inflation[k]) } else { e };
        let (nmax, nmin) = (lanes(|k| c[k] + ie[k]), lanes(|k| c[k] - ie[k]));
        let off = lanes(|k| self.o[k] - c[k]);
        let (off_yzx, ie_yzx) = (yzx(off), yzx(ie));
        let f = vabs(lanes(|k| self.d[k] * off_yzx[k] - self.d_yzx[k] * off[k]));
        let g = lanes(|k| ie[k] * self.ad_yzx[k] + ie_yzx[k] * self.ad[k]);
        (0..3).all(|k| nmax[k] >= self.lo[k] && self.hi[k] >= nmin[k] && g[k] >= f[k])
    }

    pub(crate) fn check_box(&self, b: &Box3) -> bool {
        let (c, e) = twice(b);
        self.check(c, e)
    }

    /// `dot(c1 − c0, dir) > 0` as `V3Dot` sums it, `(x + z) + y`: the second child is further and waits.
    fn second_further(&self, c0: V, c1: V) -> bool {
        let p = lanes(|k| (c1[k] - c0[k]) * self.d[k]);
        (p[0] + p[2]) + p[1] > 0.0
    }
}

fn twice(b: &Box3) -> (V, V) {
    (lanes(|k| b.max[k] + b.min[k]), lanes(|k| b.max[k] - b.min[k]))
}

/// What `AABBTreeRaycast` needs of a tree: node boxes, children pairs, leaf primitives.
trait Walkable {
    fn root(&self) -> Option<u32>;
    fn bounds(&self, n: u32) -> Box3;
    fn children(&self, n: u32) -> Option<(u32, u32)>;
    fn prims(&self, n: u32) -> &[u32];
}

impl Walkable for Tree {
    fn root(&self) -> Option<u32> {
        (!self.nodes.is_empty()).then_some(0)
    }
    fn bounds(&self, n: u32) -> Box3 {
        self.bv[n as usize]
    }
    fn children(&self, n: u32) -> Option<(u32, u32)> {
        match self.nodes[n as usize] {
            Node::Inner { pos } => Some((pos, pos + 1)),
            Node::Leaf { .. } => None,
        }
    }
    fn prims(&self, n: u32) -> &[u32] {
        match self.nodes[n as usize] {
            Node::Leaf { start, nb } => &self.indices[start as usize..(start + nb) as usize],
            Node::Inner { .. } => &[],
        }
    }
}

impl Walkable for ITree {
    fn root(&self) -> Option<u32> {
        self.root
    }
    fn bounds(&self, n: u32) -> Box3 {
        let node = &self.nodes[n as usize];
        Box3 { min: node.min, max: node.max }
    }
    fn children(&self, n: u32) -> Option<(u32, u32)> {
        let [c0, c1] = self.nodes[n as usize].childs;
        (!self.is_leaf(n)).then_some((c0, c1))
    }
    fn prims(&self, n: u32) -> &[u32] {
        let b = self.block(n);
        &b.idx[..b.nb as usize]
    }
}

/// One `AABBTreeRaycast` over `tree`; `hit(pool index, distance)` may shrink the distance.
fn walk(tree: &impl Walkable, boxes: &[Box3], test: &mut RayTest, max: &mut f32, hit: &mut impl FnMut(u32, &mut f32)) {
    let Some(root) = tree.root() else { return };
    let mut stack = vec![root];
    while let Some(mut node) = stack.pop() {
        if !test.check_box(&tree.bounds(node)) {
            continue;
        }
        let mut md = *max;
        let leaf = loop {
            let Some((a, b)) = tree.children(node) else { break true };
            let ((ca, ea), (cb, eb)) = (twice(&tree.bounds(a)), twice(&tree.bounds(b)));
            node = match (test.check(ca, ea), test.check(cb, eb)) {
                (true, true) => {
                    let further = test.second_further(ca, cb);
                    stack.push(if further { b } else { a });
                    if further { a } else { b }
                }
                (true, false) => a,
                (false, true) => b,
                (false, false) => break false,
            };
        };
        if !leaf {
            continue;
        }
        let old = *max;
        let prims = tree.prims(node);
        let box_test = prims.len() > 1;
        for &p in prims {
            if box_test && !test.check_box(&boxes[p as usize]) {
                continue;
            }
            hit(p, &mut md);
            if md < old {
                *max = md;
                test.set_distance(md);
            }
        }
    }
}

/// PhysX:Gu.ShapeData (a sphere: GuBounds.cpp:463-500) `getPrunerInflatedWorldAABB`, as AABBPruner.sweep takes
/// it: (centre, extents) of `centre ± (0 + radius)·1.01`.
pub fn sphere_sweep_box(centre: [f32; 3], radius: f32) -> ([f32; 3], [f32; 3]) {
    let e = (0.0 + radius) * 1.01;
    let (min, max) = (lanes(|k| centre[k] - e), lanes(|k| centre[k] + e));
    (lanes(|k| (min[k] + max[k]) * 0.5), lanes(|k| (max[k] - min[k]) * 0.5))
}

impl AabbPruner {
    /// PhysX:AABBPruner.raycast (`sweep_extents` None) / sweep (the query's inflated world AABB as centre
    /// `origin` and `sweep_extents`). `hit(payload, distance)` sees each candidate in vanilla's order and may
    /// shrink the distance. Call after `flush_updates`.
    pub fn cast(&self, origin: [f32; 3], dir: [f32; 3], dist: &mut f32, sweep_extents: Option<[f32; 3]>, mut hit: impl FnMut(u64, &mut f32)) {
        let payloads = &self.pool.payloads;
        let mut f = |p: u32, d: &mut f32| hit(payloads[p as usize], d);
        let boxes = &self.pool.boxes;
        let make = |max: f32| RayTest::new(origin, dir, max, sweep_extents.unwrap_or([0.0; 3]), sweep_extents.is_some());
        if let Some(t) = &self.tree {
            walk(t, boxes, &mut make(*dist), dist, &mut f);
        }
        if self.bucket.len() > 0 {
            for t in self.bucket.trees() {
                if t.root.is_some() {
                    walk(t, boxes, &mut make(*dist), dist, &mut f);
                }
            }
        }
    }
}
