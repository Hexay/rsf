//! A live hierarchy changing shape: sibling order, re-parenting, and the messages each sends. The
//! order of events is a MODEL mirrored from tools/uioracle/native/Hierarchy.cs (UI-PORT.md § Native
//! model); the handlers they reach are ports.

use crate::tree::{CompId, Kind, NodeId, Ui};

#[derive(Clone, Copy)]
enum Message {
    BeforeTransformParentChanged,
    TransformParentChanged,
    TransformChildrenChanged,
}

impl Ui {
    /// `Transform.SetSiblingIndex`: clamped; a move that changes nothing sends nothing.
    pub fn set_sibling_index(&mut self, id: NodeId, index: i32) {
        let Some(parent) = self.nodes[id].parent else { return };
        let children = &mut self.nodes[parent].children;
        let old = children.iter().position(|&c| c == id).expect("a child is in its parent's list");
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
                self.send(CompId { node: id, index }, message);
            }
        }
    }

    fn broadcast(&mut self, id: NodeId, message: Message) {
        self.notify(id, message);
        for child in self.nodes[id].children.clone() {
            self.broadcast(child, message);
        }
    }

    /// port: LayoutElement.OnBeforeTransformParentChanged
    /// port: LayoutElement.OnTransformParentChanged
    /// port: LayoutGroup.OnTransformChildrenChanged
    /// port: RustLayout.OnTransformChildrenChanged
    fn send(&mut self, c: CompId, message: Message) {
        match (message, &self.comp(c).kind) {
            (Message::BeforeTransformParentChanged | Message::TransformParentChanged, Kind::LayoutElement(_)) => self.element_set_dirty(c),
            (Message::TransformParentChanged, Kind::RustLayout(_)) => self.rust_layout_awake(c),
            (Message::TransformParentChanged, Kind::AspectRatioFitter(_)) => self.aspect_note_parent_and_update_rect(c),
            (Message::TransformChildrenChanged, Kind::Group(_)) => self.group_set_dirty(c),
            (Message::TransformChildrenChanged, Kind::RustLayout(_)) => self.rust_layout_set_dirty(c),
            _ => {}
        }
    }
}
