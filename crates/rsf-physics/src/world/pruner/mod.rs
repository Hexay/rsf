//! Unity's static scene-query pruner (PhysX-Custom `BVHPruner`, a box2d v3 tree): the live tree
//! dumped from vanilla (tools/truth `PxPruner.cs`), its leaves matched to our statics, walked in
//! vanilla's visit order (`walk`), edited by entity colliders off a Rigidbody (`entities`). See
//! research/physx-pruner.md.

mod entities;
mod node_test;
mod obb_test;
#[cfg(test)]
mod tests;
mod walk;

pub(crate) use node_test::NodeTest;

use std::collections::HashMap;

use crate::layers::Layer;
use crate::math::{Aabb, Vec3, v3};
use crate::pruner_b2::{B2Node, B2Tree};
use crate::shape::{Collider, Geom};

/// What a tree node stands for in our world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaf {
    Inner,
    Terrain,
    Static(u32),
    /// A `DynamicSet` slot: an entity collider off a Rigidbody.
    Entity(u32),
    /// A shape we do not hold (trigger, unmatched, a capture's entity none of ours took).
    Skip,
}

#[derive(Clone)]
pub struct StaticTree {
    pub(crate) tree: B2Tree,
    /// Per node.
    pub(crate) leaves: Vec<Leaf>,
    /// Statics no leaf matched: walked after the tree.
    pub(crate) outside: Vec<bool>,
    unclaimed: entities::Unclaimed,
    pub(crate) entities: EntityStats,
}

/// How our entity colliders joined the tree (`add_entity`).
#[derive(Clone, Copy, Debug, Default)]
pub struct EntityStats {
    /// Took a capture's leaf.
    pub claimed: usize,
    /// Got a new proxy.
    pub created: usize,
    /// New proxies, and moves, bounded by the collider's AABB, not its `PxShape` (meshes, convexes).
    pub aabb_proxies: usize,
    pub aabb_moves: usize,
    /// Their layers, a bit each.
    pub aabb_layers: u32,
    /// Capture leaves none of ours took.
    pub unclaimed: usize,
}

/// How a dump's leaves matched our statics.
#[derive(Clone, Copy, Debug, Default)]
pub struct TreeStats {
    pub leaves: usize,
    pub matched: usize,
    pub skipped: usize,
    pub unmatched: usize,
    pub statics_outside: usize,
    /// Solid leaves owned by an entity: the capture's, for our entity colliders to take.
    pub entity_leaves: usize,
}

struct DumpLeaf {
    node: u32,
    kind: String,
    layer: Layer,
    solid: bool,
    entity: bool,
}

fn hex(s: &str) -> Result<f32, String> {
    u32::from_str_radix(s, 16).map(f32::from_bits).map_err(|e| format!("{s}: {e}"))
}

fn num<T: std::str::FromStr>(s: Option<&str>) -> Result<T, String> {
    s.and_then(|s| s.parse().ok()).ok_or_else(|| format!("bad field {s:?}"))
}

fn kind_of(g: &Geom) -> &'static str {
    match g {
        Geom::Box(_) => "BoxCollider",
        Geom::Sphere { .. } => "SphereCollider",
        Geom::Capsule { .. } => "CapsuleCollider",
        Geom::Mesh { .. } => "MeshCollider",
    }
}

type Cell = (i32, i32, i32);

fn cell(p: Vec3) -> Cell {
    ((p.x * 4.0).floor() as i32, (p.y * 4.0).floor() as i32, (p.z * 4.0).floor() as i32) // as-ok: our leaf-matching grid
}

fn near(c: Cell) -> impl Iterator<Item = Cell> {
    // Saturating: a collider far off the map (a parked 1e30 pose) has a saturated cell.
    let add = |a: i32, d: i32| a.saturating_add(d);
    (-1..=1).flat_map(move |dx| (-1..=1).flat_map(move |dy| (-1..=1).map(move |dz| (add(c.0, dx), add(c.1, dy), add(c.2, dz)))))
}

fn node_box(n: &B2Node) -> Aabb {
    Aabb { min: v3(n.min[0], n.min[1], n.min[2]), max: v3(n.max[0], n.max[1], n.max[2]) }
}

/// The squared centre distance when `aabb` could be the collider of a leaf with box `leaf`: centres
/// within 5 cm, half extents ×1.01 within the box's.
fn fit(leaf: &Aabb, aabb: &Aabb) -> Option<f32> {
    let (c, half) = (leaf.center(), (leaf.max - leaf.min) * 0.5);
    let d = (aabb.center() - c).length_squared();
    let h = (aabb.max - aabb.min) * 0.5 * 1.01 - half;
    let tol = 0.05 + 0.02 * half.x.max(half.y).max(half.z);
    (d < 0.0025 && h.x.abs().max(h.y.abs()).max(h.z.abs()) < tol).then_some(d)
}

impl StaticTree {
    /// Parses a `PxPruner` dump and matches its leaves to `statics` by kind, layer and bounds
    /// (the pruner's box is PhysX's `computeBounds` inflated 1.01 about its centre).
    pub fn parse(text: &str, statics: &[Collider]) -> Result<(StaticTree, TreeStats), String> {
        let mut nodes: Vec<B2Node> = Vec::new();
        let mut root = None;
        let mut leaves = Vec::new();
        for line in text.lines() {
            let mut f = line.split(' ');
            match f.next() {
                Some("pruner") => root = Some(num::<i32>(f.nth(1))?),
                Some("n") => {
                    let i: usize = num(f.next())?;
                    let (c1, c2, parent): (i32, i32, i32) = (num(f.next())?, num(f.next())?, num(f.next())?);
                    let height: u16 = num(f.next())?;
                    let flags = u16::from_str_radix(f.next().unwrap_or(""), 16).map_err(|e| e.to_string())?;
                    let b: Vec<f32> = f.map(hex).collect::<Result<_, _>>()?;
                    if b.len() != 6 {
                        return Err(format!("node {i}: {} box words", b.len()));
                    }
                    if nodes.len() <= i {
                        nodes.resize(i + 1, B2Node::default());
                    }
                    nodes[i] = B2Node { layers: 0, min: [b[0], b[1], b[2]], max: [b[3], b[4], b[5]], c1, c2, parent, height, flags };
                }
                Some("leaf") => {
                    let node: u32 = num(f.next())?;
                    let rest: Vec<&str> = f.skip(2).collect();
                    if rest.len() < 4 {
                        continue;
                    }
                    leaves.push(DumpLeaf {
                        node,
                        kind: rest[0].to_string(),
                        layer: num(Some(rest[1]))?,
                        solid: rest[2] == "0",
                        entity: rest[3] != "-",
                    });
                }
                _ => {}
            }
        }
        let root = root.ok_or("no pruner line")?;
        let mut tree = B2Tree::from_nodes(nodes, root);
        let mut marks: Vec<Leaf> = tree.nodes.iter().map(|n| if n.is_leaf() { Leaf::Skip } else { Leaf::Inner }).collect();
        let mut stats = TreeStats { leaves: leaves.len(), ..Default::default() };
        let mut grid: HashMap<Cell, Vec<u32>> = HashMap::new();
        for (i, c) in statics.iter().enumerate() {
            grid.entry(cell(c.geom.aabb().center())).or_default().push(i as u32);
        }
        let mut used = vec![false; statics.len()];
        let mut unclaimed = entities::Unclaimed::default();
        for l in &leaves {
            let b = node_box(&tree.nodes[l.node as usize]);
            marks[l.node as usize] = if l.kind == "TerrainCollider" {
                stats.matched += 1;
                Leaf::Terrain
            } else if l.solid && l.entity {
                stats.skipped += 1;
                stats.entity_leaves += 1;
                unclaimed.add(l.node, &b, &l.kind, l.layer);
                Leaf::Skip
            } else if !l.solid {
                stats.skipped += 1;
                Leaf::Skip
            } else if let Some(i) = best_static(&b, l, statics, &grid, &used) {
                used[i as usize] = true;
                stats.matched += 1;
                Leaf::Static(i)
            } else {
                stats.unmatched += 1;
                Leaf::Skip
            };
            if marks[l.node as usize] != Leaf::Skip {
                tree.set_layers(l.node as i32, crate::layers::bit(l.layer));
            }
        }
        let outside: Vec<bool> = used.iter().map(|u| !u).collect();
        stats.statics_outside = outside.iter().filter(|o| **o).count();
        let entities = EntityStats { unclaimed: stats.entity_leaves, ..Default::default() };
        Ok((StaticTree { tree, leaves: marks, outside, unclaimed, entities }, stats))
    }
}

/// The unused static of the leaf's kind and layer whose bounds centre is nearest the leaf box's (`fit`).
fn best_static(b: &Aabb, l: &DumpLeaf, statics: &[Collider], grid: &HashMap<Cell, Vec<u32>>, used: &[bool]) -> Option<u32> {
    let mut best: Option<(f32, u32)> = None;
    for &i in near(cell(b.center())).flat_map(|c| grid.get(&c)).flatten() {
        let s = &statics[i as usize];
        if used[i as usize] || s.layer != l.layer || kind_of(&s.geom) != l.kind {
            continue;
        }
        if let Some(d) = fit(b, &s.geom.aabb())
            && best.is_none_or(|(bd, _)| d < bd)
        {
            best = Some((d, i));
        }
    }
    best.map(|(_, i)| i)
}
