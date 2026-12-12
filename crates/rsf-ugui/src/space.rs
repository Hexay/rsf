//! Where a RectTransform sits: localPosition from anchoredPosition, world matrices of translation and
//! scale only. A MODEL mirrored operation for operation from tools/uioracle/native/Space.cs (UI-PORT.md
//! § Native model); the managed helpers that read it (`GetWorldCorners`, `MultiplyPoint`) are ports.

use crate::scroll_math::Vec3;
use crate::tree::{NodeId, Ui, Vec2};

/// Column-major, as `Matrix4x4[int]` indexes it.
pub type Matrix = [f32; 16];

/// port: Matrix4x4.MultiplyPoint
pub(crate) fn multiply_point(m: &Matrix, point: Vec3) -> Vec3 {
    let row = |r: usize| m[r] * point[0] + m[4 + r] * point[1] + m[8 + r] * point[2] + m[12 + r];
    let num = 1.0 / row(3);
    [row(0) * num, row(1) * num, row(2) * num]
}

impl Ui {
    fn anchor_reference(&self, id: NodeId) -> Vec2 {
        let p = self.nodes[id].parent.map(|p| self.nodes[p].rt.rect).unwrap_or_default();
        let rt = &self.nodes[id].rt;
        [
            p.x + p.width * (rt.anchor_min[0] + (rt.anchor_max[0] - rt.anchor_min[0]) * rt.pivot[0]),
            p.y + p.height * (rt.anchor_min[1] + (rt.anchor_max[1] - rt.anchor_min[1]) * rt.pivot[1]),
        ]
    }

    /// `Transform.localPosition` (x, y)
    pub fn local_position(&self, id: NodeId) -> Vec2 {
        let at = self.anchor_reference(id);
        let anchored_position = self.nodes[id].rt.anchored_position;
        [anchored_position[0] + at[0], anchored_position[1] + at[1]]
    }

    /// `Transform.localPosition = value`
    pub fn set_local_position(&mut self, id: NodeId, value: Vec2) {
        let at = self.anchor_reference(id);
        self.nodes[id].rt.anchored_position = [value[0] - at[0], value[1] - at[1]];
    }

    fn world(&self, id: Option<NodeId>) -> (Vec2, Vec2) {
        let Some(id) = id else { return ([0.0; 2], [1.0; 2]) };
        let (position, scale) = self.world(self.nodes[id].parent);
        let local = self.local_position(id);
        let local_scale = self.nodes[id].rt.local_scale;
        ([position[0] + scale[0] * local[0], position[1] + scale[1] * local[1]], [scale[0] * local_scale[0], scale[1] * local_scale[1]])
    }

    /// `Transform.localToWorldMatrix`
    pub fn local_to_world_matrix(&self, id: NodeId) -> Matrix {
        let (position, scale) = self.world(Some(id));
        let mut m = [0.0; 16];
        (m[0], m[5], m[10], m[15], m[12], m[13]) = (scale[0], scale[1], 1.0, 1.0, position[0], position[1]);
        m
    }

    /// `Transform.worldToLocalMatrix`
    pub fn world_to_local_matrix(&self, id: NodeId) -> Matrix {
        let (position, scale) = self.world(Some(id));
        let mut m = [0.0; 16];
        (m[0], m[5], m[10], m[15], m[12], m[13]) = (1.0 / scale[0], 1.0 / scale[1], 1.0, 1.0, -position[0] / scale[0], -position[1] / scale[1]);
        m
    }

    /// port: RectTransform.GetLocalCorners
    fn local_corners(&self, id: NodeId) -> [Vec3; 4] {
        let rect = self.rect(id);
        let (x, y) = (rect.x, rect.y);
        let (x_max, y_max) = (rect.width + rect.x, rect.height + rect.y);
        [[x, y, 0.0], [x, y_max, 0.0], [x_max, y_max, 0.0], [x_max, y, 0.0]]
    }

    /// port: RectTransform.GetWorldCorners
    pub fn world_corners(&self, id: NodeId) -> [Vec3; 4] {
        let local_to_world_matrix = self.local_to_world_matrix(id);
        self.local_corners(id).map(|corner| multiply_point(&local_to_world_matrix, corner))
    }
}
