//! The rects clipping compares: a mask's and a graphic's in their root Canvas's space, and what a chain of
//! masks leaves. `Transform.InverseTransformPoint` is a MODEL mirrored from
//! tools/uioracle/native/Icalls.Clip.cs (UI-PORT.md § Native model).

use rsf_unity::mathf;

use crate::scroll_math::Vec3;
use crate::space::multiply_point;
use crate::tree::{NodeId, Rect, Ui};
use crate::vertex_helper::Vec4;

/// port: Rect.OrderMinMax
fn order_min_max(rect: Rect) -> Rect {
    let x_max = rect.width + rect.x;
    let y_max = rect.height + rect.y;
    let (x_min, y_min) = (mathf::min(rect.x, x_max), mathf::min(rect.y, y_max));
    Rect { x: x_min, y: y_min, width: mathf::max(rect.x, x_max) - x_min, height: mathf::max(rect.y, y_max) - y_min }
}

/// port: Rect.Overlaps
pub fn overlaps(mut rect: Rect, mut other: Rect, allow_inverse: bool) -> bool {
    if allow_inverse {
        rect = order_min_max(rect);
        other = order_min_max(other);
    }
    other.width + other.x > rect.x && other.x < rect.width + rect.x && other.height + other.y > rect.y && other.y < rect.height + rect.y
}

/// port: Clipping.FindCullAndClipWorldRect
pub fn find_cull_and_clip_world_rect(rect_mask_parents: &[(Rect, Vec4)]) -> (Rect, bool) {
    let Some(&(canvas_rect, padding)) = rect_mask_parents.first() else { return (Rect::default(), false) };
    let mut num = canvas_rect.x + padding[0];
    let mut num2 = canvas_rect.width + canvas_rect.x - padding[2];
    let mut num3 = canvas_rect.y + padding[1];
    let mut num4 = canvas_rect.height + canvas_rect.y - padding[3];
    for &(canvas_rect, padding) in &rect_mask_parents[1..] {
        if num < canvas_rect.x + padding[0] {
            num = canvas_rect.x + padding[0];
        }
        if num3 < canvas_rect.y + padding[1] {
            num3 = canvas_rect.y + padding[1];
        }
        if num2 > canvas_rect.width + canvas_rect.x - padding[2] {
            num2 = canvas_rect.width + canvas_rect.x - padding[2];
        }
        if num4 > canvas_rect.height + canvas_rect.y - padding[3] {
            num4 = canvas_rect.height + canvas_rect.y - padding[3];
        }
    }
    let valid_rect = num2 > num && num4 > num3;
    if !valid_rect {
        return (Rect::default(), false);
    }
    (Rect { x: num, y: num3, width: num2 - num, height: num4 - num3 }, true)
}

/// The node, then each ancestor: the order of `GetComponentsInParent`.
pub(crate) fn parents(ui: &Ui, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
    std::iter::successors(Some(node), |&n| ui.nodes[n].parent)
}

fn corner_rect(corners: [Vec3; 4]) -> Rect {
    Rect { x: corners[0][0], y: corners[0][1], width: corners[2][0] - corners[0][0], height: corners[2][1] - corners[0][1] }
}

/// `Transform.InverseTransformPoint`
fn inverse_transform_point(ui: &Ui, transform: NodeId, position: Vec3) -> Vec3 {
    let m = ui.world_to_local_matrix(transform);
    [m[0] * position[0] + m[12], m[5] * position[1] + m[13], position[2]]
}

/// port: RectangularVertexClipper.GetCanvasRect, RectMask2D.canvasRect
pub fn canvas_rect(ui: &Ui, mask: NodeId, c: Option<NodeId>) -> Rect {
    let Some(c) = c else { return Rect::default() };
    corner_rect(ui.world_corners(mask).map(|corner| inverse_transform_point(ui, c, corner)))
}

/// port: RectMask2D.rootCanvasRect
pub fn mask_root_canvas_rect(ui: &Ui, mask: NodeId, root_canvas: Option<NodeId>) -> Rect {
    let mut corners = ui.world_corners(mask);
    if let Some(root_canvas) = root_canvas {
        corners = corners.map(|corner| inverse_transform_point(ui, root_canvas, corner));
    }
    corner_rect(corners)
}

/// port: MaskableGraphic.rootCanvasRect
pub fn graphic_root_canvas_rect(ui: &Ui, graphic: NodeId, root_canvas: Option<NodeId>) -> Rect {
    let mut corners = ui.world_corners(graphic);
    if let Some(root_canvas) = root_canvas {
        let world_to_local_matrix = ui.world_to_local_matrix(root_canvas);
        corners = corners.map(|corner| multiply_point(&world_to_local_matrix, corner));
    }
    let (mut vector, mut vector2) = ([corners[0][0], corners[0][1]], [corners[0][0], corners[0][1]]);
    for corner in &corners[1..] {
        vector[0] = mathf::min(corner[0], vector[0]);
        vector[1] = mathf::min(corner[1], vector[1]);
        vector2[0] = mathf::max(corner[0], vector2[0]);
        vector2[1] = mathf::max(corner[1], vector2[1]);
    }
    Rect { x: vector[0], y: vector[1], width: vector2[0] - vector[0], height: vector2[1] - vector[1] }
}
