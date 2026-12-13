//! CanvasGroup: native state, and who hears `OnCanvasGroupChanged`. A MODEL mirrored from
//! tools/uioracle/native (`World.CanvasGroupChanged`); docs/client/UI-PORT.md § Native model.

use crate::tree::{CompId, Kind, NodeId, Ui};

#[derive(Clone, Copy, Debug)]
pub struct CanvasGroup {
    pub interactable: bool,
    pub ignore_parent_groups: bool,
    pub alpha: f32,
}

impl Default for CanvasGroup {
    fn default() -> Self {
        Self { interactable: true, ignore_parent_groups: false, alpha: 1.0 }
    }
}

impl Ui {
    fn canvas_group_mut(&mut self, c: CompId) -> &mut CanvasGroup {
        match &mut self.comp_mut(c).kind {
            Kind::CanvasGroup(g) => g,
            _ => panic!("not a CanvasGroup"),
        }
    }

    /// `CanvasGroup.interactable = value`
    pub fn canvas_group_set_interactable(&mut self, c: CompId, value: bool) {
        if self.canvas_group_mut(c).interactable != value {
            self.canvas_group_mut(c).interactable = value;
            self.canvas_group_changed(c.node);
        }
    }

    /// `CanvasGroup.alpha`
    pub fn canvas_group_alpha(&self, c: CompId) -> f32 {
        match &self.comp(c).kind {
            Kind::CanvasGroup(g) => g.alpha,
            _ => panic!("not a CanvasGroup"),
        }
    }

    /// `CanvasGroup.alpha = value`; gotcha: "unchanged" is the stand-in's `Equals` (NaN equals NaN, -0 equals 0 and is not stored).
    pub fn canvas_group_set_alpha(&mut self, c: CompId, value: f32) {
        let alpha = self.canvas_group_mut(c).alpha;
        if !(alpha == value || (alpha.is_nan() && value.is_nan())) {
            self.canvas_group_mut(c).alpha = value;
            self.canvas_group_changed(c.node);
        }
    }

    /// `CanvasGroup.ignoreParentGroups = value`
    pub fn canvas_group_set_ignore_parent_groups(&mut self, c: CompId, value: bool) {
        if self.canvas_group_mut(c).ignore_parent_groups != value {
            self.canvas_group_mut(c).ignore_parent_groups = value;
            self.canvas_group_changed(c.node);
        }
    }

    /// The group's object and everything active under it, pre-order: each awake component hears the message.
    pub(crate) fn canvas_group_changed(&mut self, node: NodeId) {
        if !self.nodes[node].live || !self.active_in_hierarchy(node) {
            return;
        }
        let mut stack = vec![node];
        while let Some(id) = stack.pop() {
            for index in 0..self.nodes[id].components.len() {
                let c = CompId { node: id, index };
                if self.comp(c).awake && self.comp(c).kind.is_selectable() {
                    self.selectable_on_canvas_group_changed(c);
                }
            }
            stack.extend(self.nodes[id].children.iter().rev().filter(|&&child| self.nodes[child].active_self));
        }
    }
}
