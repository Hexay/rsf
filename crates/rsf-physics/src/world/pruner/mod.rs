//! Unity's static scene-query pruner (PhysX-Custom `BVHPruner`, a box2d v3 tree): the live tree
//! dumped from vanilla (tools/truth `PxPruner.cs`), its leaves matched to our statics, walked in
//! vanilla's visit order (`walk`). See research/physx-pruner.md.

#[cfg(test)]
mod tests;
mod walk;

use std::collections::HashMap;

use crate::layers::Layer;
use crate::math::{Aabb, Vec3, v3};
use crate::shape::{Collider, Geom};

/// What a tree leaf stands for in our world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaf {
    Inner,
    Terrain,
    Static(u32),
    /// A shape we do not hold as a static (entity-owned, trigger, unmatched).
    Skip,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Node {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub c1: u32,
    pub c2: u32,
    pub leaf: Leaf,
}

pub struct StaticTree {
    pub(crate) nodes: Vec<Node>,
    pub(crate) root: u32,
    /// Statics no leaf matched: walked after the tree.
    pub(crate) outside: Vec<bool>,
}

/// How a dump's leaves matched our statics.
#[derive(Clone, Copy, Debug, Default)]
pub struct TreeStats {
    pub leaves: usize,
    pub matched: usize,
    pub skipped: usize,
    pub unmatched: usize,
    pub statics_outside: usize,
}

struct DumpLeaf {
    node: u32,
    kind: String,
    layer: Layer,
    solid_world: bool,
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

fn cell(p: Vec3) -> (i32, i32, i32) {
    ((p.x * 4.0).floor() as i32, (p.y * 4.0).floor() as i32, (p.z * 4.0).floor() as i32)
}

impl StaticTree {
    /// Parses a `PxPruner` dump and matches its leaves to `statics` by kind, layer and bounds
    /// (the pruner's box is PhysX's `computeBounds` inflated 1.01 about its centre).
    pub fn parse(text: &str, statics: &[Collider]) -> Result<(StaticTree, TreeStats), String> {
        let mut nodes: Vec<Node> = Vec::new();
        let mut root = None;
        let mut leaves = Vec::new();
        for line in text.lines() {
            let mut f = line.split(' ');
            match f.next() {
                Some("pruner") => root = Some(num::<u32>(f.nth(1))?),
                Some("n") => {
                    let i: usize = num(f.next())?;
                    let c1: i64 = num(f.next())?;
                    let c2: i64 = num(f.next())?;
                    let flags = u16::from_str_radix(f.nth(2).unwrap_or(""), 16).map_err(|e| e.to_string())?;
                    let b: Vec<f32> = f.map(hex).collect::<Result<_, _>>()?;
                    if b.len() != 6 {
                        return Err(format!("node {i}: {} box words", b.len()));
                    }
                    if nodes.len() <= i {
                        nodes.resize(i + 1, Node { min: [0.0; 3], max: [0.0; 3], c1: 0, c2: 0, leaf: Leaf::Skip });
                    }
                    let leaf = if flags & 4 != 0 { Leaf::Skip } else { Leaf::Inner };
                    nodes[i] = Node { min: [b[0], b[1], b[2]], max: [b[3], b[4], b[5]], c1: c1 as u32, c2: c2 as u32, leaf };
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
                        solid_world: rest[2] == "0" && rest[3] == "-",
                    });
                }
                _ => {}
            }
        }
        let root = root.ok_or("no pruner line")?;
        let mut stats = TreeStats { leaves: leaves.len(), ..Default::default() };
        let mut grid: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new();
        for (i, c) in statics.iter().enumerate() {
            grid.entry(cell(c.geom.aabb().center())).or_default().push(i as u32);
        }
        let mut used = vec![false; statics.len()];
        for l in &leaves {
            let n = &mut nodes[l.node as usize];
            n.leaf = if l.kind == "TerrainCollider" {
                stats.matched += 1;
                Leaf::Terrain
            } else if !l.solid_world {
                stats.skipped += 1;
                Leaf::Skip
            } else if let Some(i) = best_static(n, l, statics, &grid, &used) {
                used[i as usize] = true;
                stats.matched += 1;
                Leaf::Static(i)
            } else {
                stats.unmatched += 1;
                Leaf::Skip
            };
        }
        let outside: Vec<bool> = used.iter().map(|u| !u).collect();
        stats.statics_outside = outside.iter().filter(|o| **o).count();
        Ok((StaticTree { nodes, root, outside }, stats))
    }
}

/// The unused static of the leaf's kind and layer whose bounds centre is nearest the leaf box's
/// (within 5 cm) and whose half extents ×1.01 fit the box's.
fn best_static(n: &Node, l: &DumpLeaf, statics: &[Collider], grid: &HashMap<(i32, i32, i32), Vec<u32>>, used: &[bool]) -> Option<u32> {
    let b = Aabb { min: v3(n.min[0], n.min[1], n.min[2]), max: v3(n.max[0], n.max[1], n.max[2]) };
    let (c, half) = (b.center(), (b.max - b.min) * 0.5);
    let (x, y, z) = cell(c);
    let mut best: Option<(f32, u32)> = None;
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                for &i in grid.get(&(x + dx, y + dy, z + dz)).into_iter().flatten() {
                    let s = &statics[i as usize];
                    if used[i as usize] || s.layer != l.layer || kind_of(&s.geom) != l.kind {
                        continue;
                    }
                    let a = s.geom.aabb();
                    let d = (a.center() - c).length_squared();
                    let h = (a.max - a.min) * 0.5 * 1.01 - half;
                    let tol = 0.05 + 0.02 * half.x.max(half.y).max(half.z);
                    if d < 0.0025 && h.x.abs().max(h.y.abs()).max(h.z.abs()) < tol && best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, i));
                    }
                }
            }
        }
    }
    best.map(|(_, i)| i)
}
