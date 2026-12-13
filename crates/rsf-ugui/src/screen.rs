//! Screen points against rects, camera-less (an overlay canvas, where a screen point is a world point), and
//! MultipleDisplayUtilities in a window. Native model: UI-PORT.md § Native model.

use rsf_unity::mathf;

use crate::execute_events::PointerEventData;
use crate::navigation::{normalized, rotate};
use crate::scroll_math::Vec3;
use crate::tree::{NodeId, Ui, Vec2};

/// port: Vector3.Dot
fn dot(lhs: Vec3, rhs: Vec3) -> f32 {
    lhs[0] * rhs[0] + lhs[1] * rhs[1] + lhs[2] * rhs[2]
}

/// port: MultipleDisplayUtilities.GetRelativeMousePositionForDrag
/// port: MultipleDisplayUtilities.RelativeMouseAtScaled — `Screen.fullScreen` is false.
pub(crate) fn relative_mouse_position_for_drag(event_data: &PointerEventData) -> Option<Vec2> {
    let vector_z = event_data.display_index as f32;
    (vector_z as i32 == event_data.press_display_index).then_some(event_data.position)
}

impl Ui {
    /// port: RectTransformUtility.ScreenPointToWorldPointInRectangle
    /// port: RectTransformUtility.ScreenPointToRay
    /// port: Plane..ctor
    /// port: Plane.Raycast
    /// port: Ray.GetPoint
    fn screen_point_to_world_point_in_rectangle(&self, rect: NodeId, screen_point: Vec2) -> Option<Vec3> {
        let origin = [screen_point[0], screen_point[1], 0.0 - 100.0];
        let direction = normalized([0.0, 0.0, 1.0]);
        let m = self.local_to_world_matrix(rect);
        let position = [m[12], m[13], 0.0];
        let normal = normalized(rotate([0.0, 0.0, -1.0]));
        let distance = -dot(normal, position);
        let mut enter = 0.0;
        let num = dot(normalized([position[0] - origin[0], position[1] - origin[1], position[2] - origin[2]]), normal);
        if num != 0.0 {
            let a = dot(direction, normal);
            let num2 = -dot(origin, normal) - distance;
            if mathf::approximately(a, 0.0) {
                return None;
            }
            enter = num2 / a;
            if !(enter > 0.0) {
                return None;
            }
        }
        Some([origin[0] + direction[0] * enter, origin[1] + direction[1] * enter, origin[2] + direction[2] * enter])
    }

    /// `Transform.InverseTransformPoint`, x and y.
    fn inverse_transform_point_2d(&self, rect: NodeId, position: Vec2) -> Vec2 {
        let m = self.world_to_local_matrix(rect);
        [m[0] * position[0] + m[12], m[5] * position[1] + m[13]]
    }

    /// port: RectTransformUtility.ScreenPointToLocalPointInRectangle
    pub fn screen_point_to_local_point_in_rectangle(&self, rect: NodeId, screen_point: Vec2) -> Option<Vec2> {
        let world_point = self.screen_point_to_world_point_in_rectangle(rect, screen_point)?;
        Some(self.inverse_transform_point_2d(rect, [world_point[0], world_point[1]]))
    }

    /// port: RectTransformUtility.RectangleContainsScreenPoint
    /// port: Rect.Contains
    pub fn rectangle_contains_screen_point(&self, rect: Option<NodeId>, screen_point: Vec2) -> bool {
        let Some(rect) = rect else { return false };
        let point = self.inverse_transform_point_2d(rect, screen_point);
        let r = self.rect(rect);
        point[0] >= r.x && point[0] < r.width + r.x && point[1] >= r.y && point[1] < r.height + r.y
    }
}
