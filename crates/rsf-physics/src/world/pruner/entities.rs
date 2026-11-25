//! Entity colliders off a Rigidbody in the static pruner: BVHPruner (UnityPlayer.so 26139947) slot 0
//! addObjects 0x1f90ae0 (CreateProxy), slot 1 removeObjects 0x1f90be0 (DestroyProxy), slot 3
//! updateObjectsAndInflateBounds 0x1f90d10 (MoveProxy). A collider the capture already held takes
//! its dumped leaf instead of a new proxy (TODO(exact): the tree holds the capture's entities, ours may differ).

use std::collections::HashMap;

use super::{Cell, Leaf, StaticTree, cell, fit, kind_of, near, node_box};
use crate::layers::Layer;
use crate::math::Aabb;
use crate::pruner_aabb::Box3;
use crate::shape::Collider;

/// The dump's solid entity leaves no collider of ours has taken, by box centre cell.
#[derive(Clone, Default)]
pub(super) struct Unclaimed {
    grid: HashMap<Cell, Vec<(u32, String, Layer)>>,
}

impl Unclaimed {
    pub(super) fn add(&mut self, node: u32, b: &Aabb, kind: &str, layer: Layer) {
        self.grid.entry(cell(b.center())).or_default().push((node, kind.to_string(), layer));
    }
}

/// TODO(exact): PhysX's shape bounds (`Gu::computeBounds`); ours is the collider's AABB, inflated as
/// `Sq::inflateBounds`.
fn bounds(aabb: &Aabb) -> ([f32; 3], [f32; 3]) {
    let b = Box3::from(*aabb).inflated();
    (b.min, b.max)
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
                let p = self.tree.create_proxy(bounds(aabb), slot as i32);
                if self.leaves.len() < self.tree.nodes.len() {
                    self.leaves.resize(self.tree.nodes.len(), Leaf::Inner);
                }
                p
            }
        };
        self.leaves[node as usize] = Leaf::Entity(slot);
        node
    }

    pub(crate) fn remove_entity(&mut self, node: i32) {
        self.tree.destroy_proxy(node);
        self.leaves[node as usize] = Leaf::Inner;
    }

    pub(crate) fn move_entity(&mut self, node: i32, aabb: &Aabb) {
        self.tree.move_proxy(node, bounds(aabb));
    }

    /// The unclaimed leaf of `c`'s kind and layer nearest its bounds (`fit`), taken.
    fn claim(&mut self, c: &Collider, aabb: &Aabb) -> Option<u32> {
        let kind = kind_of(&c.geom);
        let mut best: Option<(f32, Cell, usize)> = None;
        for at in near(cell(aabb.center())) {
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
