//! Entity colliders off a Rigidbody in the static pruner: BVHPruner (UnityPlayer.so 26139947) slot 0
//! addObjects 0x1f90ae0 (CreateProxy), slot 1 removeObjects 0x1f90be0 (DestroyProxy), slot 3
//! updateObjectsAndInflateBounds 0x1f90d10 (MoveProxy). A collider the capture already held takes
//! its dumped leaf instead of a new proxy (TODO(exact): the tree holds the capture's entities, ours may differ).

use rustc_hash::{FxHashMap, FxHashSet};

use super::{Cell, Leaf, StaticTree, cell, fit, kind_of, near, node_box};
use crate::layers::{Layer, bit};
use crate::math::physx::quat_normalized_seq;
use crate::math::{Aabb, px_bounds};
use crate::pruner_aabb::Box3;
use crate::shape::{Collider, Geom};

/// The dump's solid entity leaves no collider of ours has taken, by box centre cell.
#[derive(Clone, Default)]
pub(super) struct Unclaimed {
    grid: FxHashMap<Cell, Vec<(u32, String, Layer)>>,
    /// The coarse cells from which `near` reaches a leaf ever added: one lookup rules out most colliders.
    reach: FxHashSet<Cell>,
}

/// The 8 m cell holding `cell`'s 0.25 m one.
fn coarse((x, y, z): Cell) -> Cell {
    (x >> 5, y >> 5, z >> 5)
}

impl Unclaimed {
    pub(super) fn add(&mut self, node: u32, b: &Aabb, kind: &str, layer: Layer) {
        let at = cell(b.center());
        self.grid.entry(at).or_default().push((node, kind.to_string(), layer));
        self.reach.extend(near(at).map(coarse));
    }
}

/// The box an add or a transform sync gives `c`'s leaf: `Gu::computeBounds` at `SQ_PRUNER_INFLATION` of its
/// `PxShape` (NATIVE-ORACLE.md § Static tree bounds; a map's triangle mesh has none and gives its own), else
/// (`false`) TODO(exact): the collider's AABB inflated as `Sq::inflateBounds`.
pub(super) fn bounds(c: &Collider, aabb: &Aabb) -> (([f32; 3], [f32; 3]), bool) {
    let b = match (&c.px, &c.geom) {
        (Some(s), _) => s.bounds(px_bounds::PRUNER_INFLATION),
        (None, Geom::Mesh { mesh, position, rotation, scale, convex: false }) => {
            px_bounds::mesh(quat_normalized_seq(*rotation), *position, *scale, &mesh.local_bounds(), px_bounds::PRUNER_INFLATION)
        }
        _ => {
            let b = Box3::from(*aabb).inflated();
            return ((b.min, b.max), false);
        }
    };
    (([b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z]), true)
}

impl StaticTree {
    /// The node `slot`'s collider sits on: the capture's leaf it matches, else a new proxy.
    pub(crate) fn add_entity(&mut self, slot: u32, c: &Collider, aabb: &Aabb) -> i32 {
        let node = match self.claim(c, aabb) {
            Some(n) => {
                self.entities.claimed += 1;
                self.entities.unclaimed -= 1;
                n as i32
            }
            None => {
                self.entities.created += 1;
                let (b, exact) = bounds(c, aabb);
                self.entities.aabb_proxies += usize::from(!exact);
                self.entities.aabb_layers |= u32::from(!exact) << c.layer;
                let p = self.tree.create_proxy(b, slot as i32);
                if self.leaves.len() < self.tree.nodes.len() {
                    self.leaves.resize(self.tree.nodes.len(), Leaf::Inner);
                }
                p
            }
        };
        self.leaves[node as usize] = Leaf::Entity(slot);
        self.tree.set_layers(node, bit(c.layer));
        node
    }

    pub(crate) fn remove_entity(&mut self, node: i32) {
        self.tree.destroy_proxy(node);
        self.leaves[node as usize] = Leaf::Inner;
    }

    pub(crate) fn move_entity(&mut self, node: i32, c: &Collider, aabb: &Aabb) {
        let (b, exact) = bounds(c, aabb);
        self.entities.aabb_moves += usize::from(!exact);
        self.entities.aabb_layers |= u32::from(!exact) << c.layer;
        self.tree.move_proxy(node, b);
    }

    /// The unclaimed leaf of `c`'s kind and layer nearest its bounds (`fit`), taken.
    fn claim(&mut self, c: &Collider, aabb: &Aabb) -> Option<u32> {
        let kind = kind_of(&c.geom);
        let centre = cell(aabb.center());
        if !self.unclaimed.reach.contains(&coarse(centre)) {
            return None;
        }
        let mut best: Option<(f32, Cell, usize)> = None;
        for at in near(centre) {
            for (k, (node, kd, layer)) in self.unclaimed.grid.get(&at).into_iter().flatten().enumerate() {
                if *layer != c.layer || kd != kind {
                    continue;
                }
                if let Some(d) = fit(&node_box(&self.tree.nodes[*node as usize]), aabb)
                    && best.is_none_or(|(bd, ..)| d < bd)
                {
                    best = Some((d, at, k));
                }
            }
        }
        let (_, at, k) = best?;
        let list = self.unclaimed.grid.get_mut(&at)?;
        Some(list.remove(k).0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    #[test]
    fn every_cell_that_looks_at_a_leaf_is_in_reach() {
        for p in [v3(0.0, 0.0, 0.0), v3(7.99, 8.0, -8.0), v3(-0.01, 15.9, 1e30), v3(-1e30, 3.0, -1234.6)] {
            let mut u = Unclaimed::default();
            u.add(0, &Aabb { min: p, max: p }, "BoxCollider", 0);
            let leaf = cell(p);
            // `near` is symmetric: these are the centres whose scan visits the leaf's cell.
            for centre in near(leaf) {
                assert!(near(centre).any(|c| c == leaf) && u.reach.contains(&coarse(centre)), "{centre:?}");
            }
        }
    }
}
