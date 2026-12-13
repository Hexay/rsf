//! ScrollRect per frame: bounds, LateUpdate (inertia, the elastic pull, clamping) and normalized position.

use rsf_unity::mathf;

use crate::scroll_math::{Bounds, MovementType, adjust_bounds, internal_calculate_offset, internal_get_bounds, smooth_damp};
use crate::tree::{CompId, NodeId, Ui, ValueChanged, Vec2};

/// port: Vector2.op_Inequality
pub(crate) fn vec2_ne(lhs: Vec2, rhs: Vec2) -> bool {
    let num = lhs[0] - rhs[0];
    let num2 = lhs[1] - rhs[1];
    !(num * num + num2 * num2 < 9.999_999_4e-11)
}

/// port: Bounds.op_Inequality
fn bounds_ne(lhs: &Bounds, rhs: &Bounds) -> bool {
    /// port: Vector3.op_Equality
    fn eq(lhs: [f32; 3], rhs: [f32; 3]) -> bool {
        let num = lhs[0] - rhs[0];
        let num2 = lhs[1] - rhs[1];
        let num3 = lhs[2] - rhs[2];
        num * num + num2 * num2 + num3 * num3 < 9.999_999_4e-11
    }
    !(eq(lhs.center, rhs.center) && eq(lhs.extents, rhs.extents))
}

impl Ui {
    /// port: ScrollRect.SetContentAnchoredPosition
    pub(crate) fn scroll_set_content_anchored_position(&mut self, c: CompId, content: NodeId, mut position: Vec2) {
        let s = self.scroll_rect(c);
        let anchored_position = self.nodes[content].rt.anchored_position;
        if !s.horizontal {
            position[0] = anchored_position[0];
        }
        if !s.vertical {
            position[1] = anchored_position[1];
        }
        if vec2_ne(position, anchored_position) {
            self.set_anchored_position(content, position);
            self.scroll_update_bounds(c);
        }
    }

    /// port: ScrollRect.LateUpdate
    pub(crate) fn scroll_late_update(&mut self, c: CompId) {
        let Some(content) = self.scroll_rect(c).content else { return };
        self.scroll_ensure_layout_has_rebuilt(c);
        self.scroll_update_bounds(c);
        let unscaled_delta_time = self.unscaled_delta_time;
        let mut vector = self.scroll_calculate_offset(c, [0.0; 2]);
        let s = self.scroll_rect(c).clone();
        if unscaled_delta_time > 0.0 && s.drag.dragging && s.inertia {
            self.scroll_track_drag_velocity(c, content);
        }
        if unscaled_delta_time > 0.0 && !s.drag.dragging && (vec2_ne(vector, [0.0; 2]) || vec2_ne(s.velocity, [0.0; 2])) {
            let content_position = self.nodes[content].rt.anchored_position;
            let mut anchored_position = content_position;
            let mut velocity = s.velocity;
            for i in 0..2 {
                if s.movement_type == MovementType::Elastic && vector[i] != 0.0 {
                    let mut current_velocity = velocity[i];
                    let mut num = s.elasticity;
                    if s.scrolling {
                        num *= 3.0;
                    }
                    anchored_position[i] = smooth_damp(content_position[i], content_position[i] + vector[i], &mut current_velocity, num, f32::INFINITY, unscaled_delta_time);
                    if mathf::abs(current_velocity) < 1.0 {
                        current_velocity = 0.0;
                    }
                    velocity[i] = current_velocity;
                } else if s.inertia {
                    let f = if s.scroll_wheel_velocity { self.scroll_tuning.scroll_decay } else { s.deceleration_rate };
                    velocity[i] *= mathf::pow(f, unscaled_delta_time);
                    if mathf::abs(velocity[i]) < 1.0 {
                        velocity[i] = 0.0;
                    }
                    anchored_position[i] += velocity[i] * unscaled_delta_time;
                } else {
                    velocity[i] = 0.0;
                }
            }
            if s.movement_type == MovementType::Clamped {
                vector = self.scroll_calculate_offset(c, [anchored_position[0] - content_position[0], anchored_position[1] - content_position[1]]);
                anchored_position = [anchored_position[0] + vector[0], anchored_position[1] + vector[1]];
                for i in 0..2 {
                    if vector[i] != 0.0 {
                        velocity[i] = 0.0;
                    }
                }
            }
            self.scroll_rect_mut(c).velocity = velocity;
            self.scroll_set_content_anchored_position(c, content, anchored_position);
        }
        let s = self.scroll_rect(c);
        if bounds_ne(&s.view_bounds, &s.prev_view_bounds) || bounds_ne(&s.content_bounds, &s.prev_content_bounds) || vec2_ne(self.nodes[content].rt.anchored_position, s.prev_position) {
            self.scroll_update_scrollbars(c, vector);
            let normalized_position = [self.scroll_normalized_position(c, 0), self.scroll_normalized_position(c, 1)];
            self.events.push(ValueChanged::Vec2(c.node, normalized_position));
            self.scroll_update_prev_data(c);
        }
        self.scroll_update_scrollbar_visibility(c);
        self.scroll_rect_mut(c).scrolling = false;
    }

    /// port: ScrollRect.UpdatePrevData
    pub(crate) fn scroll_update_prev_data(&mut self, c: CompId) {
        let prev_position = self.scroll_rect(c).content.map_or([0.0; 2], |content| self.nodes[content].rt.anchored_position);
        let s = self.scroll_rect_mut(c);
        s.prev_position = prev_position;
        s.prev_view_bounds = s.view_bounds;
        s.prev_content_bounds = s.content_bounds;
    }

    /// port: ScrollRect.get_horizontalNormalizedPosition
    /// port: ScrollRect.get_verticalNormalizedPosition
    pub fn scroll_normalized_position(&mut self, c: CompId, axis: usize) -> f32 {
        self.scroll_update_bounds(c);
        let s = self.scroll_rect(c);
        let (content, view) = (s.content_bounds.size()[axis], s.view_bounds.size()[axis]);
        if content <= view || mathf::approximately(content, view) {
            return if s.view_bounds.min()[axis] > s.content_bounds.min()[axis] { 1.0 } else { 0.0 };
        }
        (s.view_bounds.min()[axis] - s.content_bounds.min()[axis]) / (content - view)
    }

    /// The scrollbar's `onValueChanged` listener.
    /// port: ScrollRect.SetHorizontalNormalizedPosition
    /// port: ScrollRect.SetVerticalNormalizedPosition
    pub(crate) fn scroll_on_scrollbar_value(&mut self, c: CompId, axis: usize, value: f32) {
        if self.scroll_normalized_position(c, axis) != value {
            let scrollbar_dragging = self.scroll_rect(c).scrollbars[axis].is_some_and(|scrollbar| self.scrollbar(scrollbar).drag.is_dragging);
            self.scroll_set_normalized_position_while(c, value, axis, scrollbar_dragging);
        }
    }

    /// port: ScrollRect.set_horizontalNormalizedPosition
    /// port: ScrollRect.set_verticalNormalizedPosition
    pub fn scroll_set_normalized_position(&mut self, c: CompId, value: f32, axis: usize) {
        self.scroll_set_normalized_position_while(c, value, axis, false);
    }

    /// port: ScrollRect.SetNormalizedPosition — `scrollbar_dragging` is `m_ScrollbarDragging`, set around the listener's call.
    fn scroll_set_normalized_position_while(&mut self, c: CompId, value: f32, axis: usize, scrollbar_dragging: bool) {
        self.scroll_ensure_layout_has_rebuilt(c);
        if !scrollbar_dragging {
            self.scroll_update_bounds(c);
        }
        // C# throws here without a content.
        let Some(content) = self.scroll_rect(c).content else { return };
        let s = self.scroll_rect(c);
        let num = s.content_bounds.size()[axis] - s.view_bounds.size()[axis];
        let num2 = s.view_bounds.min()[axis] - value * num;
        let mut local_position = self.local_position(content);
        let num3 = local_position[axis] + num2 - s.content_bounds.min()[axis];
        if mathf::abs(local_position[axis] - num3) > 0.01 {
            local_position[axis] = num3;
            self.set_local_position(content, local_position);
            self.scroll_rect_mut(c).velocity[axis] = 0.0;
            self.scroll_update_bounds(c);
        }
    }

    /// port: ScrollRect.set_normalizedPosition
    pub fn scroll_set_normalized_positions(&mut self, c: CompId, value: Vec2) {
        self.scroll_set_normalized_position(c, value[0], 0);
        self.scroll_set_normalized_position(c, value[1], 1);
    }

    /// `m_ViewBounds = new Bounds(viewRect.rect.center, viewRect.rect.size); m_ContentBounds = GetBounds();`
    /// port: Rect.get_center
    pub(crate) fn scroll_read_bounds(&mut self, c: CompId) {
        let view_rect = self.scroll_view_rect(c);
        let rect = self.rect(view_rect);
        let view_bounds = Bounds::new([rect.x + rect.width * 0.5, rect.y + rect.height * 0.5, 0.0], [rect.width, rect.height, 0.0]);
        let content_bounds = self.scroll_get_bounds(c);
        let s = self.scroll_rect_mut(c);
        s.view_bounds = view_bounds;
        s.content_bounds = content_bounds;
    }

    /// port: ScrollRect.UpdateBounds
    /// port: Bounds.set_size
    pub(crate) fn scroll_update_bounds(&mut self, c: CompId) {
        self.scroll_read_bounds(c);
        let Some(content) = self.scroll_rect(c).content else { return };
        let content_pivot = self.nodes[content].rt.pivot;
        let s = self.scroll_rect_mut(c);
        let mut content_size = s.content_bounds.size();
        let mut content_pos = s.content_bounds.center;
        adjust_bounds(&s.view_bounds, content_pivot, &mut content_size, &mut content_pos);
        s.content_bounds.extents = content_size.map(|v| v * 0.5);
        s.content_bounds.center = content_pos;
        // The Clamped branch that follows in C# writes locals alone: it changes nothing.
    }

    /// port: ScrollRect.GetBounds
    fn scroll_get_bounds(&mut self, c: CompId) -> Bounds {
        let Some(content) = self.scroll_rect(c).content else { return Bounds::default() };
        let corners = self.world_corners(content);
        let view_rect = self.scroll_view_rect(c);
        internal_get_bounds(&corners, &self.world_to_local_matrix(view_rect))
    }

    /// port: ScrollRect.CalculateOffset
    pub(crate) fn scroll_calculate_offset(&self, c: CompId, delta: Vec2) -> Vec2 {
        let s = self.scroll_rect(c);
        internal_calculate_offset(&s.view_bounds, &s.content_bounds, s.horizontal, s.vertical, s.movement_type, delta)
    }
}
