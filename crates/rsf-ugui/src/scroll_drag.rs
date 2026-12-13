//! ScrollRect under a dragging pointer: the content follows the cursor, rubber-banded past the view when
//! elastic, and LateUpdate measures the velocity that inertia takes over on release.

use rsf_unity::mathf;

use crate::execute_events::{InputButton, PointerEventData};
use crate::scroll_math::MovementType;
use crate::tree::{CompId, NodeId, Ui, Vec2};

/// `m_Dragging`, `m_PointerStartLocalCursor`, `m_ContentStartPosition`
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollDrag {
    pub dragging: bool,
    pub pointer_start_local_cursor: Vec2,
    pub content_start_position: Vec2,
}

/// port: ScrollRect.RubberDelta
fn rubber_delta(over_stretching: f32, view_size: f32) -> f32 {
    (1.0 - 1.0 / (mathf::abs(over_stretching) * 0.55 / view_size + 1.0)) * view_size * mathf::sign(over_stretching)
}

impl Ui {
    /// port: ScrollRect.OnInitializePotentialDrag
    pub fn scroll_on_initialize_potential_drag(&mut self, c: CompId, event_data: &PointerEventData) {
        if event_data.button == InputButton::Left {
            self.scroll_rect_mut(c).velocity = [0.0; 2];
        }
    }

    /// port: ScrollRect.OnBeginDrag
    pub fn scroll_on_begin_drag(&mut self, c: CompId, event_data: &PointerEventData) {
        if event_data.button != InputButton::Left || !self.scroll_is_active(c) {
            return;
        }
        self.scroll_update_bounds(c);
        let s = self.scroll_rect(c);
        let Some(content) = s.content.filter(|_| s.scrolling_needed(0) || s.scrolling_needed(1)) else { return };
        let view_rect = self.scroll_view_rect(c);
        let pointer_start_local_cursor = self.screen_point_to_local_point_in_rectangle(view_rect, event_data.position).unwrap_or([0.0; 2]);
        let content_start_position = self.nodes[content].rt.anchored_position;
        let s = self.scroll_rect_mut(c);
        s.drag = ScrollDrag { dragging: true, pointer_start_local_cursor, content_start_position };
        s.scroll_wheel_velocity = false;
    }

    /// port: ScrollRect.OnEndDrag
    pub fn scroll_on_end_drag(&mut self, c: CompId, event_data: &PointerEventData) {
        if event_data.button == InputButton::Left {
            self.scroll_rect_mut(c).drag.dragging = false;
        }
    }

    /// port: ScrollRect.OnDrag
    pub fn scroll_on_drag(&mut self, c: CompId, event_data: &PointerEventData) {
        if !self.scroll_rect(c).drag.dragging || event_data.button != InputButton::Left || !self.scroll_is_active(c) {
            return;
        }
        let view_rect = self.scroll_view_rect(c);
        let Some(local_point) = self.screen_point_to_local_point_in_rectangle(view_rect, event_data.position) else { return };
        let Some(content) = self.scroll_rect(c).content else { return };
        self.scroll_update_bounds(c);
        let s = self.scroll_rect(c);
        let (drag, elastic, view_size) = (s.drag, s.movement_type == MovementType::Elastic, s.view_bounds.size());
        let vector = [local_point[0] - drag.pointer_start_local_cursor[0], local_point[1] - drag.pointer_start_local_cursor[1]];
        let mut vector2 = [drag.content_start_position[0] + vector[0], drag.content_start_position[1] + vector[1]];
        let anchored_position = self.nodes[content].rt.anchored_position;
        let vector3 = self.scroll_calculate_offset(c, [vector2[0] - anchored_position[0], vector2[1] - anchored_position[1]]);
        for i in 0..2 {
            vector2[i] += vector3[i];
            if elastic && vector3[i] != 0.0 {
                vector2[i] -= rubber_delta(vector3[i], view_size[i]);
            }
        }
        self.scroll_set_content_anchored_position(c, content, vector2);
    }

    /// LateUpdate's `m_Dragging && m_Inertia` block: the velocity eases towards the frame's content speed.
    /// port: Vector3.Lerp
    pub(crate) fn scroll_track_drag_velocity(&mut self, c: CompId, content: NodeId) {
        let unscaled_delta_time = self.unscaled_delta_time;
        let anchored_position = self.nodes[content].rt.anchored_position;
        let s = self.scroll_rect_mut(c);
        let t = mathf::clamp01(unscaled_delta_time * 10.0);
        for i in 0..2 {
            let b = (anchored_position[i] - s.prev_position[i]) / unscaled_delta_time;
            s.velocity[i] += (b - s.velocity[i]) * t;
        }
    }
}
