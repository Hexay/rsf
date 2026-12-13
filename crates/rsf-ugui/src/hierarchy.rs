//! A live hierarchy changing shape: sibling order, re-parenting, and the messages each sends. The
//! order of events is a MODEL mirrored from tools/uioracle/native/Hierarchy.cs (UI-PORT.md § Native
//! model); the handlers they reach are ports (`messages`).

use crate::messages::HierarchyMessage as Message;
use crate::tree::{CompId, NodeId, Ui, Vec2};

impl Ui {
    /// port: RectTransform.GetParentSize
    pub(crate) fn parent_size(&self, id: NodeId) -> Vec2 {
        self.nodes[id].parent.map_or([0.0; 2], |p| self.nodes[p].rt.rect.size())
    }

    /// port: RectTransform.SetSizeWithCurrentAnchors
    pub fn set_size_with_current_anchors(&mut self, id: NodeId, axis: usize, size: f32) {
        let mut vector = self.nodes[id].rt.size_delta;
        let rt = &self.nodes[id].rt;
        vector[axis] = size - self.parent_size(id)[axis] * (rt.anchor_max[axis] - rt.anchor_min[axis]);
        self.set_size_delta(id, vector);
    }

    /// `Transform.SetSiblingIndex`: clamped; a move that changes nothing sends nothing.
    pub fn set_sibling_index(&mut self, id: NodeId, index: i32) {
        let Some(parent) = self.nodes[id].parent else { return };
        let children = &mut self.nodes[parent].children;
        let Some(old) = children.iter().position(|&c| c == id) else { return };
        let index = index.clamp(0, children.len() as i32 - 1) as usize;
        if index == old {
            return;
        }
        children.remove(old);
        children.insert(index, id);
        self.notify(parent, Message::TransformChildrenChanged);
    }

    /// `Transform.SetParent(parent, false)`; a parent inside the moved subtree is refused.
    pub fn set_parent(&mut self, id: NodeId, parent: Option<NodeId>) {
        if self.nodes[id].parent == parent {
            return;
        }
        let mut at = parent;
        while let Some(a) = at {
            if a == id {
                return;
            }
            at = self.nodes[a].parent;
        }
        let live = self.nodes[id].live;
        let was = self.active_in_hierarchy(id);
        if live {
            self.broadcast(id, Message::BeforeTransformParentChanged);
        }
        let old = self.nodes[id].parent;
        if let Some(old) = old {
            self.nodes[old].children.retain(|&c| c != id);
        }
        self.nodes[id].parent = parent;
        if let Some(parent) = parent {
            self.nodes[parent].children.push(id);
        }
        if live {
            let now = self.active_in_hierarchy(id);
            if was && !now {
                self.deactivate_object(id);
            } else if !was && now {
                self.activate_object(id);
            }
            self.broadcast(id, Message::TransformParentChanged);
            for changed in [old, parent].into_iter().flatten() {
                self.notify(changed, Message::TransformChildrenChanged);
            }
        }
        self.update_rect(id);
    }

    fn notify(&mut self, id: NodeId, message: Message) {
        if !self.nodes[id].live || !self.active_in_hierarchy(id) {
            return;
        }
        for index in 0..self.nodes[id].components.len() {
            if self.nodes[id].components[index].awake {
                self.on_hierarchy_message(CompId { node: id, index }, message);
            }
        }
    }

    fn broadcast(&mut self, id: NodeId, message: Message) {
        self.notify(id, message);
        for child in self.nodes[id].children.clone() {
            self.broadcast(child, message);
        }
    }

    /// `CanvasUpdateRegistry.ParentCount`
    pub(crate) fn parent_count(&self, id: NodeId) -> i32 {
        let mut parent = self.nodes[id].parent;
        let mut num = 0;
        while let Some(p) = parent {
            num += 1;
            parent = self.nodes[p].parent;
        }
        num
    }
}
