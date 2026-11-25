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
        for i in 0..self.slots.len() as u32 {
            if let Some(s) = self.slots[i as usize].as_mut() {
                s.proxy = None;
            }
            self.join_tree(i);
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
        }
    }

    pub(super) fn leave_tree(&mut self, proxy: Option<i32>) {
        if let (Some(tree), Some(p)) = (self.tree.as_mut(), proxy) {
            tree.remove_entity(p);
        }
    }
}
