//! port: Sq::IncrementalAABBTree (SqIncrementalAABBTree.cpp, PhysX 4.1.2; SUPPORT_TREE_ROTATION 1):
//! the bucket tree new objects go in while the main tree rebuilds. Nodes come in pairs from a pool
//! reused LIFO (`Ps::Pool`), as are the leaves' index blocks, so node identity behaves as PhysX's
//! pointers do (the core's mapping holds them). Rotation: `incremental_rotate.rs`.

use super::Box3;
use super::tree::LIMIT;

pub(crate) const NONE: u32 = u32::MAX;

#[derive(Clone, Copy)]
pub(crate) struct INode {
    pub(crate) min: [f32; 3],
    pub(crate) max: [f32; 3],
    pub(crate) parent: u32,
    /// `mChilds`: `[indices block, NONE]` for a leaf (`mIndices` shares the first slot).
    pub(crate) childs: [u32; 2],
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Indices {
    pub(crate) nb: u32,
    pub(crate) idx: [u32; LIMIT as usize],
}

#[derive(Default)]
pub(crate) struct ITree {
    pub(crate) nodes: Vec<INode>,
    free_pairs: Vec<u32>,
    pub(crate) blocks: Vec<Indices>,
    free_blocks: Vec<u32>,
    pub(crate) root: Option<u32>,
}

const BLANK: INode = INode { min: [0.0; 3], max: [0.0; 3], parent: NONE, childs: [NONE; 2] };

pub(crate) fn min3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| a[k].min(b[k]))
}

pub(crate) fn max3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| a[k].max(b[k]))
}

fn any_grtr(a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).any(|k| a[k] > b[k])
}

impl ITree {
    pub(crate) fn is_leaf(&self, n: u32) -> bool {
        self.nodes[n as usize].childs[1] == NONE
    }

    pub(crate) fn block(&self, n: u32) -> &Indices {
        &self.blocks[self.nodes[n as usize].childs[0] as usize]
    }

    fn block_mut(&mut self, n: u32) -> &mut Indices {
        let b = self.nodes[n as usize].childs[0];
        &mut self.blocks[b as usize]
    }

    pub(crate) fn alloc_pair(&mut self) -> u32 {
        if let Some(p) = self.free_pairs.pop() {
            self.nodes[p as usize] = BLANK;
            self.nodes[p as usize + 1] = BLANK;
            return p;
        }
        let p = self.nodes.len() as u32;
        self.nodes.extend([BLANK, BLANK]);
        p
    }

    pub(crate) fn free_pair(&mut self, p: u32) {
        self.free_pairs.push(p);
    }

    fn alloc_block(&mut self) -> u32 {
        if let Some(b) = self.free_blocks.pop() {
            return b;
        }
        self.blocks.push(Indices::default());
        self.blocks.len() as u32 - 1
    }

    pub(crate) fn free_block(&mut self, b: u32) {
        self.free_blocks.push(b);
    }

    /// PhysX:IncrementalAABBTree.release
    pub(crate) fn release(&mut self) {
        *self = ITree::default();
    }

    /// PhysX:updateHierarchyAfterInsert
    pub(crate) fn grow_up(&mut self, node: u32) {
        let (mut test, mut parent) = (node, self.nodes[node as usize].parent);
        while parent != NONE {
            let (t, p) = (self.nodes[test as usize], self.nodes[parent as usize]);
            if !(any_grtr(p.min, t.min) || any_grtr(t.max, p.max)) {
                break;
            }
            let [c0, c1] = p.childs.map(|c| self.nodes[c as usize]);
            let pn = &mut self.nodes[parent as usize];
            pn.min = min3(c0.min, c1.min);
            pn.max = max3(c0.max, c1.max);
            test = parent;
            parent = pn.parent;
        }
    }

    /// PhysX:addPrimitiveIntoNode
    fn add_into(&mut self, node: u32, index: u32, b: &Box3) {
        let blk = self.block_mut(node);
        blk.idx[blk.nb as usize] = index;
        blk.nb += 1;
        let n = &mut self.nodes[node as usize];
        n.min = min3(n.min, b.min);
        n.max = max3(n.max, b.max);
        self.grow_up(node);
    }

    /// A leaf's box from its primitives' (`updateHierarchyAfterRemove`'s and `splitLeafNode`'s loop).
    fn leaf_bounds(&self, blk: &Indices, bounds: &[Box3]) -> ([f32; 3], [f32; 3]) {
        let first = &bounds[blk.idx[0] as usize];
        let (mut min, mut max) = (first.min, first.max);
        for &i in &blk.idx[1..blk.nb as usize] {
            min = min3(min, bounds[i as usize].min);
            max = max3(max, bounds[i as usize].max);
        }
        (min, max)
    }

    /// PhysX:updateHierarchyAfterRemove
    pub(crate) fn shrink_up(&mut self, node: u32, bounds: &[Box3]) {
        let (min, max) = if self.is_leaf(node) {
            self.leaf_bounds(self.block(node), bounds)
        } else {
            let [c0, c1] = self.nodes[node as usize].childs.map(|c| self.nodes[c as usize]);
            (min3(c0.min, c1.min), max3(c0.max, c1.max))
        };
        let n = &mut self.nodes[node as usize];
        (n.min, n.max) = (min, max);
        let mut parent = n.parent;
        while parent != NONE {
            let [c0, c1] = self.nodes[parent as usize].childs.map(|c| self.nodes[c as usize]);
            let (min, max) = (min3(c0.min, c1.min), max3(c0.max, c1.max));
            let p = &mut self.nodes[parent as usize];
            if p.min == min && p.max == max {
                break;
            }
            (p.min, p.max) = (min, max);
            parent = p.parent;
        }
    }

    /// PhysX:IncrementalAABBTree.splitLeafNode — returns the leaf `index` went into.
    fn split_leaf(&mut self, node: u32, index: u32, b: &Box3, bounds: &[Box3]) -> u32 {
        let child0 = self.alloc_pair();
        let child1 = child0 + 1;
        let new_block = self.alloc_block();
        let n = self.nodes[node as usize];
        let (new_min, new_max) = (min3(n.min, b.min), max3(n.max, b.max));
        let center: [f32; 3] = std::array::from_fn(|k| (new_max[k] + new_min[k]) * 0.5);
        let vars: [f32; 3] = std::array::from_fn(|k| new_max[k] - new_min[k]);
        let axis = {
            let m = usize::from(vars[1] > vars[0]);
            if vars[2] > vars[m] { 2 } else { m }
        };
        let old_block = n.childs[0];
        self.nodes[child0 as usize] = INode { parent: node, childs: [old_block, NONE], ..BLANK };
        self.nodes[child1 as usize] = INode { parent: node, childs: [new_block, NONE], ..BLANK };
        let (mut c0, mut c1) = (self.blocks[old_block as usize], Indices::default());
        let pc = |i: u32| (bounds[i as usize].min[axis] + bounds[i as usize].max[axis]) * 0.5;
        for i in (0..c0.nb as usize).rev() {
            if center[axis] >= pc(c0.idx[i]) {
                c1.idx[c1.nb as usize] = c0.idx[i];
                c1.nb += 1;
                c0.nb -= 1;
                c0.idx[i] = c0.idx[c0.nb as usize];
            }
        }
        let ret = if c0.nb == 0 || c1.nb == LIMIT {
            c0.nb = 1;
            c0.idx[0] = index;
            child0
        } else if c0.nb == LIMIT {
            c1.nb = 1;
            c1.idx[0] = index;
            child1
        } else if center[axis] >= pc(index) {
            c1.idx[c1.nb as usize] = index;
            c1.nb += 1;
            child1
        } else {
            c0.idx[c0.nb as usize] = index;
            c0.nb += 1;
            child0
        };
        self.blocks[old_block as usize] = c0;
        self.blocks[new_block as usize] = c1;
        for (c, blk) in [(child0, c0), (child1, c1)] {
            let (min, max) = self.leaf_bounds(&blk, bounds);
            (self.nodes[c as usize].min, self.nodes[c as usize].max) = (min, max);
        }
        let n = &mut self.nodes[node as usize];
        n.childs = [child0, child1];
        (n.min, n.max) = (new_min, new_max);
        self.grow_up(node);
        ret
    }

    /// PhysX:traversalDirection — 1 when the test centre is nearer child 1's; with `test_rotation`,
    /// flags a child pair whose volumes differ more than 3× (its larger child in `largest`).
    pub(crate) fn direction(&self, node: u32, center: [f32; 3], test_rotation: bool, rotate: &mut bool, largest: &mut u32) -> u32 {
        let [c0, c1] = self.nodes[node as usize].childs.map(|c| self.nodes[c as usize]);
        let d0: [f32; 3] = std::array::from_fn(|k| center[k] - (c0.max[k] + c0.min[k]));
        let d1: [f32; 3] = std::array::from_fn(|k| center[k] - (c1.max[k] + c1.min[k]));
        if test_rotation {
            let s0: [f32; 3] = std::array::from_fn(|k| c0.max[k] - c0.min[k]);
            let s1: [f32; 3] = std::array::from_fn(|k| c1.max[k] - c1.min[k]);
            let (v0, v1) = (s0[0] * s0[1] * s0[2], s1[0] * s1[1] * s1[2]);
            if v0 * 3.0 < v1 || v1 * 3.0 < v0 {
                *largest = if v0 > v1 { 0 } else { 1 };
                *rotate = true;
            }
        }
        let dot = |d: [f32; 3]| (d[0] * d[0] + d[1] * d[1]) + d[2] * d[2];
        u32::from(dot(d0) > dot(d1))
    }

    fn child(&self, node: u32, i: u32) -> u32 {
        self.nodes[node as usize].childs[i as usize]
    }

    /// PhysX:IncrementalAABBTree.insert — the leaf `index` went into, `None` after a rotation.
    pub(crate) fn insert(&mut self, index: u32, bounds: &[Box3], changed: &mut Vec<u32>) -> Option<u32> {
        let b = bounds[index as usize];
        let Some(root) = self.root else {
            let blk = self.alloc_block();
            self.blocks[blk as usize] = Indices { nb: 1, idx: [index, 0, 0, 0] };
            let r = self.alloc_pair();
            self.nodes[r as usize] = INode { min: b.min, max: b.max, parent: NONE, childs: [blk, NONE] };
            self.root = Some(r);
            return Some(r);
        };
        if self.is_leaf(root) {
            if self.block(root).nb < LIMIT {
                self.add_into(root, index, &b);
                return Some(root);
            }
            if changed.first() == Some(&root) {
                changed.pop();
            }
            let ret = self.split_leaf(root, index, &b, bounds);
            let new_root = self.nodes[ret as usize].parent;
            self.root = Some(new_root);
            let [c0, c1] = self.nodes[new_root as usize].childs;
            let sibling = if c0 == ret { c1 } else { c0 };
            if self.is_leaf(sibling) {
                changed.push(sibling);
            }
            changed.push(ret);
            return Some(ret);
        }
        let center: [f32; 3] = std::array::from_fn(|k| b.max[k] + b.min[k]);
        let (mut rotation_node, mut largest, mut rotate, mut test_rotation) = (NONE, 0, false, true);
        let dir = self.direction(root, center, test_rotation, &mut rotate, &mut largest);
        if rotate && !self.is_leaf(self.child(root, largest)) {
            rotation_node = root;
            test_rotation = false;
        }
        let mut base = self.child(root, dir);
        while !self.is_leaf(base) {
            let dir = self.direction(base, center, test_rotation, &mut rotate, &mut largest);
            if rotation_node == NONE && rotate && !self.is_leaf(self.child(base, largest)) {
                rotation_node = base;
                test_rotation = false;
            }
            base = self.child(base, dir);
        }
        let mut ret = if self.block(base).nb < LIMIT {
            self.add_into(base, index, &b);
            if changed.first() != Some(&base) {
                changed.push(base);
            }
            Some(base)
        } else {
            if changed.first() == Some(&base) {
                changed.pop();
            }
            let r = self.split_leaf(base, index, &b, bounds);
            let [c0, c1] = self.nodes[self.nodes[r as usize].parent as usize].childs;
            changed.extend([c0, c1]);
            Some(r)
        };
        if rotation_node != NONE {
            self.rotate(rotation_node, changed, largest, bounds, true);
            ret = None;
        }
        ret
    }

    /// PhysX:IncrementalAABBTree.updateFast
    pub(crate) fn update_fast(&mut self, node: u32, index: u32, bounds: &[Box3], changed: &mut Vec<u32>) -> Option<u32> {
        let b = &bounds[index as usize];
        let n = &self.nodes[node as usize];
        if !(any_grtr(n.min, b.max) || any_grtr(b.min, n.max)) {
            self.shrink_up(node, bounds);
            return Some(node);
        }
        if let Some(removed) = self.remove(node, index, bounds)
            && self.is_leaf(removed)
        {
            changed.push(removed);
        }
        self.insert(index, bounds, changed)
    }

    /// PhysX:IncrementalAABBTree.remove — the parent that absorbed the emptied leaf's sibling.
    pub(crate) fn remove(&mut self, node: u32, index: u32, bounds: &[Box3]) -> Option<u32> {
        if self.block(node).nb > 1 {
            let blk = self.block_mut(node);
            if let Some(i) = (0..blk.nb as usize).rev().find(|&i| blk.idx[i] == index) {
                blk.nb -= 1;
                blk.idx[i] = blk.idx[blk.nb as usize];
            }
            self.shrink_up(node, bounds);
            return None;
        }
        if Some(node) == self.root {
            self.free_pair(node);
            self.root = None;
            return None;
        }
        let parent = self.nodes[node as usize].parent;
        let pair = self.collapse(parent, node);
        if self.nodes[parent as usize].parent != NONE {
            self.shrink_up(self.nodes[parent as usize].parent, bounds);
        }
        let blk = self.nodes[node as usize].childs[0];
        self.free_block(blk);
        self.free_pair(pair);
        Some(parent)
    }

    /// `parent` takes the place of its child other than `gone` (remove's and rotateTree's shared
    /// step); returns the pair the two children were, for the caller to free.
    pub(crate) fn collapse(&mut self, parent: u32, gone: u32) -> u32 {
        let [c0, c1] = self.nodes[parent as usize].childs;
        let remaining = if c0 == gone { c1 } else { c0 };
        let r = self.nodes[remaining as usize];
        let p = &mut self.nodes[parent as usize];
        (p.min, p.max) = (r.min, r.max);
        p.childs = r.childs;
        if r.childs[1] != NONE {
            for c in r.childs {
                self.nodes[c as usize].parent = parent;
            }
        }
        c0
    }

    /// PhysX:IncrementalAABBTree.fixupTreeIndices
    pub(crate) fn fixup(&mut self, node: u32, index: u32, new_index: u32) {
        let blk = self.block_mut(node);
        if let Some(i) = (0..blk.nb as usize).find(|&i| blk.idx[i] == index) {
            blk.idx[i] = new_index;
        }
    }

    /// PhysX:AABBTreeOverlap over this tree: child 0 first, a leaf's primitives in order.
    pub(crate) fn visit(&self, f: &mut impl FnMut(u32)) {
        let Some(root) = self.root else { return };
        let mut stack = vec![root];
        while let Some(mut at) = stack.pop() {
            while !self.is_leaf(at) {
                let [c0, c1] = self.nodes[at as usize].childs;
                stack.push(c1);
                at = c0;
            }
            let blk = self.block(at);
            blk.idx[..blk.nb as usize].iter().for_each(|&i| f(i));
        }
    }
}
