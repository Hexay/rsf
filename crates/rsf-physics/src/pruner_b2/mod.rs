//! port: PhysX-Custom `Sq::BVHPruner`'s tree, box2d v3.0 `dynamic_tree.c` in 3D (UnityPlayer.so
//! 26139947): init 0x1f93280, AllocateNode 0x1f93360, CreateProxy 0x1f94ba0, DestroyProxy 0x1f94c30,
//! MoveProxy 0x1f94c80, b2InsertLeaf 0x1f94630, b2RemoveLeaf 0x1f949a0; b2FindBestSibling and
//! b2RotateNodes in `sibling`/`rotate`. Unlike box2d: costs are surface areas, a leaf is
//! `flags & LEAF`, and RemoveLeaf's refit stops at the first unchanged ancestor.
//! Oracle: `rsf-physics b2-check` (docs/physics/PHYSICS.md § Pruner order).

mod rotate;
mod sibling;
#[cfg(test)]
mod tests;

pub const NULL: i32 = -1;
pub const ALLOCATED: u16 = 1;
pub const ENLARGED: u16 = 2;
pub const LEAF: u16 = 4;

/// The native 40-byte node, and ours: `layers`. A free node's `parent` links the free list; a leaf's `c1` is its user data.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct B2Node {
    /// The layer bits of every leaf under it, at least (`B2Tree::set_layers`).
    pub layers: i32,
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub c1: i32,
    pub c2: i32,
    pub parent: i32,
    pub height: u16,
    pub flags: u16,
}

impl B2Node {
    pub fn is_leaf(&self) -> bool {
        self.flags & LEAF != 0
    }

    fn bounds(&self) -> Bounds {
        (self.min, self.max)
    }
}

pub type Bounds = ([f32; 3], [f32; 3]);

/// SSE `minss a, b`: `b` unless `a` is strictly less.
fn minss(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

fn maxss(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

fn union(a: Bounds, b: Bounds) -> Bounds {
    (std::array::from_fn(|i| minss(a.0[i], b.0[i])), std::array::from_fn(|i| maxss(a.1[i], b.1[i])))
}

/// The cost every b2 function uses: `2((dx·dy + dx·dz) + dy·dz)`.
fn area((lo, hi): Bounds) -> f32 {
    let (x, y, z) = (hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
    let s = (x * y + x * z) + y * z;
    s + s
}

fn up(a: u16, b: u16) -> u16 {
    a.max(b).wrapping_add(1)
}

#[derive(Clone, Debug)]
pub struct B2Tree {
    pub nodes: Vec<B2Node>,
    pub root: i32,
    pub count: i32,
    pub proxies: i32,
    pub free: i32,
}

impl B2Tree {
    /// Tree init: `2·max(n, 16) − 1` nodes, all on the free list.
    pub fn new(n: i32) -> B2Tree {
        let cap = 2 * if n > 15 { n } else { 16 } - 1;
        let mut t = B2Tree { nodes: vec![B2Node::default(); cap as usize], root: NULL, count: 0, proxies: 0, free: 0 };
        t.chain(0);
        t
    }

    /// A dumped tree (`PxPruner.cs`: its allocated nodes); the rest go on the free list in index order.
    /// TODO(exact): the capture's free list and capacity (node indices never change a walk's order).
    pub fn from_nodes(mut nodes: Vec<B2Node>, root: i32) -> B2Tree {
        let (mut free, mut count, mut proxies) = (NULL, 0, 0);
        for i in (0..nodes.len()).rev() {
            if nodes[i].flags & ALLOCATED == 0 {
                nodes[i].parent = free;
                free = i as i32;
            } else {
                count += 1;
                proxies += i32::from(nodes[i].is_leaf());
            }
        }
        B2Tree { nodes, root, count, proxies, free }
    }

    fn chain(&mut self, from: usize) {
        let last = self.nodes.len() - 1;
        for i in from..last {
            self.nodes[i].parent = i as i32 + 1;
        }
        self.nodes[last].parent = NULL;
    }

    fn node(&self, i: i32) -> &B2Node {
        &self.nodes[i as usize]
    }

    fn node_mut(&mut self, i: i32) -> &mut B2Node {
        &mut self.nodes[i as usize]
    }

    /// The pool grows by half when the free list is empty.
    fn allocate(&mut self) -> i32 {
        if self.free == NULL {
            let cap = self.nodes.len() as i32;
            self.nodes.resize((cap + (cap >> 1)) as usize, B2Node::default());
            self.chain(self.count as usize);
            self.free = self.count;
        }
        let i = self.free;
        let n = self.node_mut(i);
        let next = n.parent;
        *n = B2Node { c1: NULL, c2: NULL, parent: NULL, flags: ALLOCATED, ..Default::default() };
        self.free = next;
        self.count += 1;
        i
    }

    /// Height is left as it was.
    fn free_node(&mut self, i: i32) {
        let free = self.free;
        let n = self.node_mut(i);
        n.parent = free;
        n.flags = 0;
        self.free = i;
        self.count -= 1;
    }

    fn set_bounds(&mut self, i: i32, (min, max): Bounds) {
        let n = self.node_mut(i);
        n.min = min;
        n.max = max;
    }

    pub fn create_proxy(&mut self, b: Bounds, user: i32) -> i32 {
        let p = self.allocate();
        *self.node_mut(p) = B2Node { layers: 0, min: b.0, max: b.1, c1: user, c2: 0, parent: NULL, height: 0, flags: ALLOCATED | LEAF };
        self.insert_leaf(p, true);
        self.proxies += 1;
        p
    }

    pub fn destroy_proxy(&mut self, p: i32) {
        self.remove_leaf(p);
        self.free_node(p);
        self.proxies -= 1;
    }

    /// Re-inserts without rotations.
    pub fn move_proxy(&mut self, p: i32, b: Bounds) {
        self.remove_leaf(p);
        self.set_bounds(p, b);
        self.insert_leaf(p, false);
    }

    /// Puts leaf `p` on `layers` (a new proxy is on none).
    pub fn set_layers(&mut self, p: i32, layers: i32) {
        self.node_mut(p).layers = layers;
        let mut i = self.node(p).parent;
        while i != NULL {
            let n = self.node_mut(i);
            n.layers |= layers;
            i = n.parent;
        }
    }

    pub fn user(&self, p: i32) -> i32 {
        self.node(p).c1
    }

    fn insert_leaf(&mut self, leaf: i32, rotate: bool) {
        if self.root == NULL {
            self.root = leaf;
            self.node_mut(leaf).parent = NULL;
            return;
        }
        let lb = self.node(leaf).bounds();
        let sibling = self.find_best_sibling(lb);
        let old_parent = self.node(sibling).parent;
        let np = self.allocate();
        let s = *self.node(sibling);
        let n = self.node_mut(np);
        n.parent = old_parent;
        (n.min, n.max) = union(lb, s.bounds());
        n.height = s.height.wrapping_add(1);
        if old_parent == NULL {
            self.root = np;
        } else if self.node(old_parent).c1 == sibling {
            self.node_mut(old_parent).c1 = np;
        } else {
            self.node_mut(old_parent).c2 = np;
        }
        let n = self.node_mut(np);
        n.c1 = sibling;
        n.c2 = leaf;
        self.node_mut(sibling).parent = np;
        self.node_mut(leaf).parent = np;
        let mut i = np;
        while i != NULL {
            let n = *self.node(i);
            let (a, b) = (*self.node(n.c1), *self.node(n.c2));
            let m = self.node_mut(i);
            (m.min, m.max) = union(a.bounds(), b.bounds());
            m.height = up(a.height, b.height);
            m.layers = a.layers | b.layers;
            m.flags |= (a.flags | b.flags) & ENLARGED;
            if rotate {
                self.rotate(i);
            }
            i = self.node(i).parent;
        }
    }

    fn remove_leaf(&mut self, leaf: i32) {
        if leaf == self.root {
            self.root = NULL;
            return;
        }
        let parent = self.node(leaf).parent;
        let p = *self.node(parent);
        let sibling = if p.c1 == leaf { p.c2 } else { p.c1 };
        let gp = p.parent;
        if gp == NULL {
            self.root = sibling;
            self.node_mut(sibling).parent = NULL;
            self.free_node(parent);
            return;
        }
        if self.node(gp).c1 == parent {
            self.node_mut(gp).c1 = sibling;
        } else {
            self.node_mut(gp).c2 = sibling;
        }
        self.node_mut(sibling).parent = gp;
        self.free_node(parent);
        let mut i = gp;
        while i != NULL {
            let n = *self.node(i);
            let (a, b) = (*self.node(n.c1), *self.node(n.c2));
            let bounds = union(a.bounds(), b.bounds());
            let height = up(a.height, b.height);
            if bounds == n.bounds() && height == n.height {
                return;
            }
            let m = self.node_mut(i);
            (m.min, m.max) = bounds;
            m.height = height;
            m.layers = a.layers | b.layers;
            i = m.parent;
        }
    }
}
