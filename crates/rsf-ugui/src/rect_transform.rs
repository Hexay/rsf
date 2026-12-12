//! RectTransform's managed helpers (CoreModule) and Rust.UI's RectTransformEx. Each property write goes
//! through the native setters, so a component reacting to one write is seen by the next read, as in C#.

use crate::tree::{NodeId, Ui, Vec2};

/// `RectTransform.Edge`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// port: Vector2.op_Equality
fn approximately_equal(lhs: Vec2, rhs: Vec2) -> bool {
    let num = lhs[0] - rhs[0];
    let num2 = lhs[1] - rhs[1];
    num * num + num2 * num2 < 9.999_999_4e-11
}

impl Ui {
    /// port: RectTransform.SetInsetAndSizeFromParentEdge
    pub fn set_inset_and_size_from_parent_edge(&mut self, id: NodeId, edge: Edge, inset: f32, size: f32) {
        let index = usize::from(matches!(edge, Edge::Top | Edge::Bottom));
        let flag = matches!(edge, Edge::Top | Edge::Right);
        let value = if flag { 1.0 } else { 0.0 };
        let mut vector = self.nodes[id].rt.anchor_min;
        vector[index] = value;
        self.set_anchor_min(id, vector);
        vector = self.nodes[id].rt.anchor_max;
        vector[index] = value;
        self.set_anchor_max(id, vector);
        let mut vector2 = self.nodes[id].rt.size_delta;
        vector2[index] = size;
        self.set_size_delta(id, vector2);
        let mut vector3 = self.nodes[id].rt.anchored_position;
        let pivot = self.nodes[id].rt.pivot[index];
        vector3[index] = if flag { -inset - size * (1.0 - pivot) } else { inset + size * pivot };
        self.set_anchored_position(id, vector3);
    }

    /// port: RectTransform.get_offsetMin
    pub fn offset_min(&self, id: NodeId) -> Vec2 {
        let rt = &self.nodes[id].rt;
        [rt.anchored_position[0] - rt.size_delta[0] * rt.pivot[0], rt.anchored_position[1] - rt.size_delta[1] * rt.pivot[1]]
    }

    /// port: RectTransform.get_offsetMax
    pub fn offset_max(&self, id: NodeId) -> Vec2 {
        let rt = &self.nodes[id].rt;
        [rt.anchored_position[0] + rt.size_delta[0] * (1.0 - rt.pivot[0]), rt.anchored_position[1] + rt.size_delta[1] * (1.0 - rt.pivot[1])]
    }

    /// port: RectTransform.set_offsetMin
    pub fn set_offset_min(&mut self, id: NodeId, value: Vec2) {
        let current = self.offset_min(id);
        let vector = [value[0] - current[0], value[1] - current[1]];
        let size_delta = self.nodes[id].rt.size_delta;
        self.set_size_delta(id, [size_delta[0] - vector[0], size_delta[1] - vector[1]]);
        let rt = &self.nodes[id].rt;
        let anchored_position = [rt.anchored_position[0] + vector[0] * (1.0 - rt.pivot[0]), rt.anchored_position[1] + vector[1] * (1.0 - rt.pivot[1])];
        self.set_anchored_position(id, anchored_position);
    }

    /// port: RectTransform.set_offsetMax
    pub fn set_offset_max(&mut self, id: NodeId, value: Vec2) {
        let current = self.offset_max(id);
        let vector = [value[0] - current[0], value[1] - current[1]];
        let size_delta = self.nodes[id].rt.size_delta;
        self.set_size_delta(id, [size_delta[0] + vector[0], size_delta[1] + vector[1]]);
        let rt = &self.nodes[id].rt;
        let anchored_position = [rt.anchored_position[0] + vector[0] * rt.pivot[0], rt.anchored_position[1] + vector[1] * rt.pivot[1]];
        self.set_anchored_position(id, anchored_position);
    }

    /// port: RectTransformEx.SetSize
    pub fn set_size(&mut self, trans: NodeId, new_size: Vec2) -> bool {
        let size = self.rect(trans).size();
        let vector = [new_size[0] - size[0], new_size[1] - size[1]];
        let pivot = self.nodes[trans].rt.pivot;
        let offset_min = self.offset_min(trans);
        let offset_max = self.offset_max(trans);
        let vector2 = [offset_min[0] - vector[0] * pivot[0], offset_min[1] - vector[1] * pivot[1]];
        let vector3 = [offset_max[0] + vector[0] * (1.0 - pivot[0]), offset_max[1] + vector[1] * (1.0 - pivot[1])];
        if approximately_equal(vector3, offset_max) && approximately_equal(vector2, offset_min) {
            return false;
        }
        self.set_offset_min(trans, vector2);
        self.set_offset_max(trans, vector3);
        true
    }

    /// port: RectTransformEx.SetWidth
    pub fn set_width(&mut self, trans: NodeId, new_size: f32) -> bool {
        let height = self.rect(trans).height;
        self.set_size(trans, [new_size, height])
    }

    /// port: RectTransformEx.SetHeight
    pub fn set_height(&mut self, trans: NodeId, new_size: f32) -> bool {
        let width = self.rect(trans).width;
        self.set_size(trans, [width, new_size])
    }
}
