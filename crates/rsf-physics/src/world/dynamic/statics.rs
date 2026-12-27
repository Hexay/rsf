//! The world's static pruner as queries see it: the dumped tree (`pruner::StaticTree`) with this
//! set's entity colliders off a Rigidbody in it (`pruner::entities`).

use super::{DynamicHandle, DynamicSet};
use crate::shape::Collider;
use crate::world::pruner::StaticTree;

impl DynamicSet {
    pub(crate) fn static_tree(&self) -> Option<&StaticTree> {
        self.tree.as_ref()
    }

    /// A fresh copy of the world's tree; live entity colliders join it in slot order.
    pub(crate) fn set_static_tree(&mut self, tree: Option<StaticTree>) {
        self.tree = tree;
        self.tree_layers = 0;
        self.moves.clear();
        for i in 0..self.slots.len() as u32 {
            if let Some(s) = self.slots[i as usize].as_mut() {
                s.proxy = None;
                s.queued = false;
            }
            self.join_tree(i);
        }
    }

    pub(crate) fn static_moves_pending(&self) -> bool {
        !self.moves.is_empty()
    }

    /// BVHPruner's updateObjectsAndInflateBounds (UnityPlayer.so 26139947 0x1f90d10) as one
    /// transform sync (the next query, `autoSyncTransforms`, or the step) runs it: each moved collider
    /// once, at its last bounds, in creation order (tools/truth MoveOrderOracle; PHYSICS.md § Exact ties).
    /// TODO(exact): vanilla's order is its pool's, which a swap-remove may reorder.
    pub(crate) fn flush_static_moves(&mut self) {
        let mut moves = std::mem::take(&mut self.moves);
        moves.sort_by_key(|&i| self.slots[i as usize].as_ref().map_or(0, |s| s.seq));
        for i in moves {
            if let (Some(tree), Some(Some(s))) = (self.tree.as_mut(), self.slots.get_mut(i as usize)) {
                s.queued = false;
                if let Some(p) = s.proxy {
                    tree.move_entity(p, &s.collider, &s.aabb);
                }
            }
        }
    }

    /// The live collider in slot `index`.
    pub(crate) fn live(&self, index: u32) -> Option<(DynamicHandle, &Collider)> {
        let s = self.slots.get(index as usize)?.as_ref()?;
        Some((DynamicHandle { index, generation: s.generation }, &s.collider))
    }

    pub(super) fn join_tree(&mut self, index: u32) {
        if let (Some(tree), Some(Some(s))) = (self.tree.as_mut(), self.slots.get_mut(index as usize))
            && s.body.is_none()
        {
            s.proxy = Some(tree.add_entity(index, &s.collider, &s.aabb));
            self.tree_layers |= crate::layers::bit(s.collider.layer);
        }
    }

    /// Whether the tree may hold an entity collider on a layer of `mask`.
    pub(crate) fn tree_sees(&self, mask: i32) -> bool {
        self.tree_layers & mask != 0
    }

    pub(super) fn leave_tree(&mut self, proxy: Option<i32>) {
        if let (Some(tree), Some(p)) = (self.tree.as_mut(), proxy) {
            tree.remove_entity(p);
        }
    }
}
