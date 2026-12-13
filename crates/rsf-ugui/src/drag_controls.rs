//! Pointer presses and drags on a Slider and a Scrollbar, and the Scrollbar's click-repeat routine.
//! Screen points are camera-less (screen.rs); the routine waits on WaitForEndOfFrame (UI-PORT.md § Native model).

use rsf_unity::mathf;

use crate::execute_events::{InputButton, PointerEventData};
use crate::navigation::rect_center;
use crate::screen::relative_mouse_position_for_drag;
use crate::slider::Direction;
use crate::tree::{CompId, NodeId, Ui, Vec2};

/// Scrollbar's drag state: `m_Offset`, `m_DragStartSize`, `isPointerDownAndNotDragging`, `IsDragging`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollbarDrag {
    pub offset: Vec2,
    pub drag_start_size: f32,
    pub is_pointer_down_and_not_dragging: bool,
    pub is_dragging: bool,
}

impl Ui {
    /// port: Slider.MayDrag
    /// port: Scrollbar.MayDrag
    fn may_drag(&self, c: CompId, event_data: &PointerEventData) -> bool {
        self.is_active_and_enabled(c) && self.selectable(c).is_interactable() && event_data.button == InputButton::Left
    }

    /// port: Slider.UpdateDrag
    fn slider_update_drag(&mut self, c: CompId, event_data: &PointerEventData) {
        let s = self.slider(c);
        let Some(rect_transform) = s.handle_container_rect.or(s.fill_container_rect) else { return };
        let (axis, reverse_value, offset) = (s.direction.axis(), s.direction.reverse_value(), s.offset);
        let rect = self.rect(rect_transform);
        let size = [rect.width, rect.height];
        if !(size[axis] > 0.0) {
            return;
        }
        let Some(position) = relative_mouse_position_for_drag(event_data) else { return };
        let Some(local_point) = self.screen_point_to_local_point_in_rectangle(rect_transform, position) else { return };
        let local_point = [local_point[0] - rect.x, local_point[1] - rect.y];
        let num = mathf::clamp01((local_point[axis] - offset[axis]) / size[axis]);
        self.slider_set_normalized_value(c, if reverse_value { 1.0 - num } else { num });
    }

    /// port: Slider.OnPointerDown
    pub fn slider_on_pointer_down(&mut self, c: CompId, event_data: &PointerEventData) {
        if !self.may_drag(c, event_data) {
            return;
        }
        self.selectable_on_pointer_down(c, true);
        self.slider_mut(c).offset = [0.0; 2];
        let s = self.slider(c);
        let (handle_rect, press) = (s.handle_rect, event_data.press_screen_position);
        if s.handle_container_rect.is_some() && self.rectangle_contains_screen_point(handle_rect, press) {
            if let Some(local_point) = handle_rect.and_then(|handle_rect| self.screen_point_to_local_point_in_rectangle(handle_rect, press)) {
                self.slider_mut(c).offset = local_point;
            }
        } else {
            self.slider_update_drag(c, event_data);
        }
    }

    /// port: Slider.OnDrag
    pub fn slider_on_drag(&mut self, c: CompId, event_data: &PointerEventData) {
        if self.may_drag(c, event_data) {
            self.slider_update_drag(c, event_data);
        }
    }

    /// port: Scrollbar.UpdateDrag — the overload that takes the event.
    fn scrollbar_update_drag_to(&mut self, c: CompId, event_data: &PointerEventData) {
        let Some(container_rect) = self.scrollbar(c).container_rect.filter(|_| event_data.button == InputButton::Left) else { return };
        if let Some(position) = relative_mouse_position_for_drag(event_data) {
            self.scrollbar_update_drag(c, container_rect, position);
        }
    }

    /// port: Scrollbar.UpdateDrag
    fn scrollbar_update_drag(&mut self, c: CompId, container_rect: NodeId, position: Vec2) {
        let Some(local_point) = self.screen_point_to_local_point_in_rectangle(container_rect, position) else { return };
        let s = self.scrollbar(c);
        let (axis, drag) = (s.direction.axis(), s.drag);
        let rect = self.rect(container_rect);
        let num = if axis == 0 { rect.width } else { rect.height };
        let num2 = num * drag.drag_start_size;
        let mut handle_corner = [local_point[0] - drag.offset[0] - rect.x, local_point[1] - drag.offset[1] - rect.y];
        handle_corner[axis] -= num2 * 0.5;
        let num3 = num * (1.0 - drag.drag_start_size);
        if !(num3 <= 0.0) {
            self.scrollbar_do_update_drag(c, handle_corner, num3);
        }
    }

    /// port: Scrollbar.DoUpdateDrag
    fn scrollbar_do_update_drag(&mut self, c: CompId, handle_corner: Vec2, remaining_size: f32) {
        let input = match self.scrollbar(c).direction {
            Direction::LeftToRight => mathf::clamp01(handle_corner[0] / remaining_size),
            Direction::RightToLeft => mathf::clamp01(1.0 - handle_corner[0] / remaining_size),
            Direction::BottomToTop => mathf::clamp01(handle_corner[1] / remaining_size),
            Direction::TopToBottom => mathf::clamp01(1.0 - handle_corner[1] / remaining_size),
        };
        self.scrollbar_set(c, input, true);
    }

    /// port: Scrollbar.HandleContainsScreenPoint
    fn scrollbar_handle_contains_screen_point(&self, handle_rect: NodeId, screen_point: Vec2) -> bool {
        self.rectangle_contains_screen_point(Some(handle_rect), screen_point)
            || self.nodes[handle_rect].children.iter().any(|&child| self.rectangle_contains_screen_point(Some(child), screen_point))
    }

    /// port: Scrollbar.OnBeginDrag
    pub fn scrollbar_on_begin_drag(&mut self, c: CompId, event_data: &PointerEventData) {
        self.scrollbar_mut(c).drag.is_pointer_down_and_not_dragging = false;
        if !self.may_drag(c, event_data) || self.scrollbar(c).container_rect.is_none() {
            return;
        }
        let size = self.scrollbar(c).size;
        let drag = &mut self.scrollbar_mut(c).drag;
        (drag.offset, drag.drag_start_size, drag.is_dragging) = ([0.0; 2], size, true);
        // A container is the handle's parent: the handle is there.
        let Some(handle_rect) = self.scrollbar(c).handle_rect else { return };
        let press = event_data.press_screen_position;
        if self.scrollbar_handle_contains_screen_point(handle_rect, press)
            && let Some(local_point) = self.screen_point_to_local_point_in_rectangle(handle_rect, press)
        {
            let center = rect_center(self.rect(handle_rect));
            self.scrollbar_mut(c).drag.offset = [local_point[0] - center[0], local_point[1] - center[1]];
        }
    }

    /// port: Scrollbar.OnDrag
    pub fn scrollbar_on_drag(&mut self, c: CompId, event_data: &PointerEventData) {
        if self.may_drag(c, event_data) {
            self.scrollbar_update_drag_to(c, event_data);
        }
    }

    /// port: Scrollbar.OnPointerDown
    pub fn scrollbar_on_pointer_down(&mut self, c: CompId, event_data: &PointerEventData) {
        if !self.may_drag(c, event_data) {
            return;
        }
        self.selectable_on_pointer_down(c, true);
        self.scrollbar_mut(c).drag.is_pointer_down_and_not_dragging = true;
        // StartCoroutine runs the routine to its first yield.
        if self.scrollbar_click_repeat_step(c, event_data.press_screen_position) {
            self.input.click_repeats.push((c, event_data.press_screen_position));
        }
    }

    /// port: Scrollbar.ClickRepeat — one turn of the loop; false once the routine has ended.
    fn scrollbar_click_repeat_step(&mut self, c: CompId, screen_position: Vec2) -> bool {
        let s = self.scrollbar(c);
        if !s.drag.is_pointer_down_and_not_dragging {
            // Its StopCoroutine names the scrollbar's latest routine, which ends at this same test.
            return false;
        }
        if !self.rectangle_contains_screen_point(s.handle_rect, screen_position) {
            let Some(container_rect) = s.container_rect else {
                self.logged_exceptions += 1;
                return false;
            };
            self.scrollbar_update_drag(c, container_rect, screen_position);
        }
        true
    }

    /// The frame's WaitForEndOfFrame turn: after the canvas update, routines in the order started.
    pub(crate) fn step_end_of_frame(&mut self) {
        for (c, screen_position) in std::mem::take(&mut self.input.click_repeats) {
            if self.scrollbar_click_repeat_step(c, screen_position) {
                self.input.click_repeats.push((c, screen_position));
            }
        }
    }

    /// port: Scrollbar.OnPointerUp
    pub fn scrollbar_on_pointer_up(&mut self, c: CompId, event_data: &PointerEventData) {
        self.selectable_on_pointer_up(c, event_data.button == InputButton::Left);
        let drag = &mut self.scrollbar_mut(c).drag;
        (drag.is_pointer_down_and_not_dragging, drag.is_dragging) = (false, false);
    }
}
