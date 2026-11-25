//! port: Sq::AABBTree's build (GuAABBTreeBuild.cpp `subdivide`/`split`, SqAABBTree.cpp
//! `progressiveBuild`/`flatten`) and Sq::AABBTreeUpdateMap. Node boxes and their refit:
//! `tree_refit.rs`; the ray/sweep walk over them: `ray.rs`.

use std::collections::VecDeque;

use super::Box3;
use super::pool::INVALID;
use super::tree_refit::{vmax, vmin};

/// `NB_OBJECTS_PER_NODE` (SqAABBPruner.cpp:61).
pub(crate) const LIMIT: u32 = 4;

#[derive(Clone, Copy)]
struct BuildNode {
    min: [f32; 3],
    max: [f32; 3],
    /// First of the Pos/Neg pair (Neg = pos + 1); `None`: a leaf.
    pos: Option<u32>,
    node_index: u32,
    nb: u32,
}

/// A runtime node: a leaf's primitives are `indices[start..start + nb]`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Node {
    Inner { pos: u32 },
    Leaf { start: u32, nb: u32 },
}

pub(crate) struct Tree {
    pub(crate) nodes: Vec<Node>,
    pub(crate) indices: Vec<u32>,
    pub(crate) total_prims: u32,
    /// `mBV` by node.
    pub(crate) bv: Vec<Box3>,
    /// `mParentIndices` (the root is its own parent).
    pub(crate) parents: Vec<u32>,
    /// `mRefitBitmask`.
    pub(crate) marked: Vec<bool>,
}

/// An in-progress build over a snapshot of the pool's boxes (`mBuilder` + `mNewTree`'s stack).
pub(crate) struct Build {
    boxes: Vec<Box3>,
    cache: Vec<[f32; 3]>,
    indices: Vec<u32>,
    nodes: Vec<BuildNode>,
    fifo: VecDeque<u32>,
    total_prims: u32,
}

impl Build {
    /// PhysX:AABBTree.buildInit / Gu.initAABBTreeBuild — the root over every primitive.
    pub(crate) fn new(boxes: Vec<Box3>) -> Build {
        let n = boxes.len() as u32;
        let cache = boxes.iter().map(|b| std::array::from_fn(|k| (b.max[k] + b.min[k]) * 0.5)).collect();
        let root = BuildNode { min: [0.0; 3], max: [0.0; 3], pos: None, node_index: 0, nb: n };
        let mut fifo = VecDeque::new();
        fifo.push_back(0);
        Build { boxes, cache, indices: (0..n).collect(), nodes: vec![root], fifo, total_prims: 0 }
    }

    pub(crate) fn primitives(&self) -> u32 {
        self.boxes.len() as u32
    }

    /// PhysX:AABBTreeBuildNode.subdivide
    fn subdivide(&mut self, at: u32) {
        let BuildNode { node_index, nb, .. } = self.nodes[at as usize];
        let prims = &mut self.indices[node_index as usize..(node_index + nb) as usize];
        let first = prims[0] as usize;
        let (mut min, mut max, mut means) = (self.boxes[first].min, self.boxes[first].max, self.cache[first]);
        for &p in &prims[1..] {
            let (b, c) = (&self.boxes[p as usize], &self.cache[p as usize]);
            for k in 0..3 {
                means[k] += c[k];
            }
            (min, max) = (vmin(min, b.min), vmax(max, b.max));
        }
        let node = &mut self.nodes[at as usize];
        (node.min, node.max) = (min, max);
        let coeff = 1.0 / nb as f32;
        means = means.map(|m| m * coeff);
        if nb <= LIMIT {
            return;
        }
        let mut vars = [0.0f32; 3];
        for &p in prims.iter() {
            let c = &self.cache[p as usize];
            for k in 0..3 {
                let d = c[k] - means[k];
                vars[k] += d * d;
            }
        }
        let coeff1 = 1.0 / (nb - 1) as f32;
        vars = vars.map(|v| v * coeff1);
        let axis = largest_axis(vars);
        // port: split — the node box's centre on `axis`; Pos (greater) entries swapped to the front.
        let split = (min[axis] + max[axis]) * 0.5;
        let mut nb_pos = 0;
        for i in 0..prims.len() {
            let index = prims[i];
            if self.cache[index as usize][axis] > split {
                prims[i] = prims[nb_pos];
                prims[nb_pos] = index;
                nb_pos += 1;
            }
        }
        let mut nb_pos = nb_pos as u32;
        if nb_pos == 0 || nb_pos == nb {
            nb_pos = nb >> 1;
        }
        let pos = self.nodes.len() as u32;
        self.nodes[at as usize].pos = Some(pos);
        let child = |node_index, nb| BuildNode { min: [0.0; 3], max: [0.0; 3], pos: None, node_index, nb };
        self.nodes.push(child(node_index, nb_pos));
        self.nodes.push(child(node_index + nb_pos, nb - nb_pos));
    }

    /// PhysX:AABBTree.progressiveBuild(progress 1, limit) — false once the stack had emptied
    /// before this call (the tree is then complete: `finish`).
    pub(crate) fn step(&mut self, limit: u32) -> bool {
        if self.fifo.is_empty() {
            return false;
        }
        let mut total = 0;
        while total < limit {
            let Some(at) = self.fifo.pop_front() else { break };
            // port: incrementalBuildHierarchy
            self.subdivide(at);
            if let Some(pos) = self.nodes[at as usize].pos {
                self.fifo.push_back(pos + 1);
                self.fifo.push_back(pos);
            }
            let nb = self.nodes[at as usize].nb;
            self.total_prims += nb;
            total += nb;
        }
        true
    }

    /// PhysX:Gu.buildAABBTree's recursion (`_buildHierarchy`): the whole tree at once.
    pub(crate) fn run(mut self) -> Tree {
        self.fifo.clear();
        self.recurse(0);
        self.finish()
    }

    fn recurse(&mut self, at: u32) {
        self.subdivide(at);
        if let Some(pos) = self.nodes[at as usize].pos {
            self.recurse(pos);
            self.recurse(pos + 1);
        }
        self.total_prims += self.nodes[at as usize].nb;
    }

    /// PhysX:AABBTree.buildEnd / flatten — runtime nodes in allocation order.
    pub(crate) fn finish(self) -> Tree {
        let nodes: Vec<Node> = self
            .nodes
            .iter()
            .map(|n| match n.pos {
                Some(pos) => Node::Inner { pos },
                None => Node::Leaf { start: n.node_index, nb: n.nb },
            })
            .collect();
        let mut parents = vec![0; nodes.len()];
        for (i, n) in nodes.iter().enumerate() {
            if let Node::Inner { pos } = *n {
                parents[pos as usize] = i as u32;
                parents[pos as usize + 1] = i as u32;
            }
        }
        let bv = self.nodes.iter().map(|n| Box3 { min: n.min, max: n.max }).collect();
        let marked = vec![false; nodes.len()];
        Tree { nodes, indices: self.indices, total_prims: self.total_prims, bv, parents, marked }
    }
}

/// PhysX:Ps::largestAxis
fn largest_axis(v: [f32; 3]) -> usize {
    let m = usize::from(v[1] > v[0]);
    if v[2] > v[m] { 2 } else { m }
}

impl Tree {
    /// PhysX:AABBTreeOverlap's walk: Pos child first, Neg pushed; a leaf's primitives in order.
    pub(crate) fn visit(&self, mut f: impl FnMut(u32)) {
        let mut stack = vec![0u32];
        while let Some(mut at) = stack.pop() {
            loop {
                match self.nodes[at as usize] {
                    Node::Leaf { start, nb } => {
                        self.indices[start as usize..(start + nb) as usize].iter().for_each(|&i| f(i));
                        break;
                    }
                    Node::Inner { pos } => {
                        stack.push(pos + 1);
                        at = pos;
                    }
                }
            }
        }
    }
}

/// PhysX:Sq::AABBTreeUpdateMap — pool index → the leaf holding it.
#[derive(Default)]
pub(crate) struct TreeMap(Vec<u32>);

impl TreeMap {
    /// PhysX:AABBTreeUpdateMap.initMap
    pub(crate) fn init(&mut self, size: u32, tree: &Tree) {
        self.0 = vec![INVALID; size as usize];
        for (i, n) in tree.nodes.iter().enumerate() {
            if let Node::Leaf { start, nb } = *n {
                for &p in &tree.indices[start as usize..(start + nb) as usize] {
                    self.0[p as usize] = i as u32;
                }
            }
        }
    }

    pub(crate) fn release(&mut self) {
        self.0.clear();
    }

    pub(crate) fn get(&self, pool_index: u32) -> u32 {
        self.0.get(pool_index as usize).copied().unwrap_or(INVALID)
    }

    /// PhysX:AABBTreeUpdateMap.invalidate — `removed` leaves its leaf (swapped past the count);
    /// the leaf holding `relocated` (the pool's last, moved into `removed`) points at `removed`.
    pub(crate) fn invalidate(&mut self, removed: u32, relocated: u32, tree: &mut Tree) {
        let (n0, n1) = (self.get(removed), self.get(relocated));
        if n0 != INVALID
            && let Node::Leaf { start, nb } = &mut tree.nodes[n0 as usize]
        {
            let prims = &mut tree.indices[*start as usize..(*start + *nb) as usize];
            if let Some(i) = prims.iter().position(|&p| p == removed) {
                let last = prims.len() - 1;
                prims[i] = INVALID;
                prims.swap(i, last);
                *nb -= 1;
                self.0[removed as usize] = INVALID;
            }
        }
        if n1 != INVALID
            && removed != relocated
            && let Node::Leaf { start, nb } = tree.nodes[n1 as usize]
        {
            let prims = &mut tree.indices[start as usize..(start + nb) as usize];
            if let Some(i) = prims.iter().position(|&p| p == relocated) {
                prims[i] = removed;
                self.0[removed as usize] = n1;
                self.0[relocated as usize] = INVALID;
            }
        }
    }
}
