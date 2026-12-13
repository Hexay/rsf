//! ScrollRect's state, lifecycle and the wheel. Per frame: `scroll_update`; layout side: `scroll_layout`.
//! Index 0 of a per-axis pair is the horizontal member, 1 the vertical one.
//! Dragging: `scroll_drag`.

use rsf_unity::mathf;

use crate::scroll_math::{Bounds, MovementType};
use crate::tree::{CanvasElement, CompId, Kind, NodeId, Ui, Vec2};

/// `ScrollRect.ScrollbarVisibility`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollbarVisibility {
    #[default]
    Permanent,
    AutoHide,
    AutoHideAndExpandViewport,
}

/// ScrollRect's static tuning fields (not in stock uGUI).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollTuning {
    pub global_sensitivity: f32,
    pub scroll_speed: f32,
    pub scroll_decay: f32,
    pub scroll_max_velocity: f32,
}

impl Default for ScrollTuning {
    fn default() -> Self {
        Self { global_sensitivity: 1.0, scroll_speed: 150.0, scroll_decay: 0.0001, scroll_max_velocity: 8000.0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScrollRect {
    pub content: Option<NodeId>,
    pub horizontal: bool,
    pub vertical: bool,
    pub movement_type: MovementType,
    pub elasticity: f32,
    pub inertia: bool,
    pub deceleration_rate: f32,
    pub viewport: Option<NodeId>,
    pub scrollbars: [Option<CompId>; 2],
    pub scrollbar_visibility: [ScrollbarVisibility; 2],
    pub scrollbar_spacing: [f32; 2],
    pub velocity: Vec2,
    pub(crate) view_rect: Option<NodeId>,
    pub(crate) content_bounds: Bounds,
    pub(crate) view_bounds: Bounds,
    pub(crate) scrolling: bool,
    pub(crate) scroll_wheel_velocity: bool,
    pub(crate) prev_position: Vec2,
    pub(crate) prev_content_bounds: Bounds,
    pub(crate) prev_view_bounds: Bounds,
    pub(crate) has_rebuilt_layout: bool,
    /// `m_HSliderExpand`, `m_VSliderExpand`
    pub(crate) slider_expand: [bool; 2],
    /// `m_HSliderHeight`, `m_VSliderWidth`
    pub(crate) slider_extent: [f32; 2],
    pub(crate) scrollbar_rects: [Option<NodeId>; 2],
    pub drag: crate::scroll_drag::ScrollDrag,
}

impl Default for ScrollRect {
    fn default() -> Self {
        Self {
            content: None,
            horizontal: true,
            vertical: true,
            movement_type: MovementType::Elastic,
            elasticity: 0.1,
            inertia: true,
            deceleration_rate: 0.135,
            viewport: None,
            scrollbars: [None; 2],
            scrollbar_visibility: [ScrollbarVisibility::Permanent; 2],
            scrollbar_spacing: [0.0; 2],
            velocity: [0.0; 2],
            view_rect: None,
            content_bounds: Bounds::default(),
            view_bounds: Bounds::default(),
            scrolling: false,
            scroll_wheel_velocity: false,
            prev_position: [0.0; 2],
            prev_content_bounds: Bounds::default(),
            prev_view_bounds: Bounds::default(),
            has_rebuilt_layout: false,
            slider_expand: [false; 2],
            slider_extent: [0.0; 2],
            scrollbar_rects: [None; 2],
            drag: Default::default(),
        }
    }
}

impl ScrollRect {
    /// port: ScrollRect.get_hScrollingNeeded
    /// port: ScrollRect.get_vScrollingNeeded
    pub(crate) fn scrolling_needed(&self, axis: usize) -> bool {
        self.content_bounds.size()[axis] > self.view_bounds.size()[axis] + 0.01
    }

    /// The state a vector records: velocity, both bounds, the previous position, the cached scrollbar extents, five flags.
    pub fn snapshot(&self) -> (Vec<f32>, [bool; 5]) {
        let mut floats = self.velocity.to_vec();
        for bounds in [&self.content_bounds, &self.view_bounds] {
            floats.extend(bounds.center);
            floats.extend(bounds.extents);
        }
        floats.extend(self.prev_position);
        floats.extend(self.slider_extent);
        (floats, [self.has_rebuilt_layout, self.slider_expand[0], self.slider_expand[1], self.scrolling, self.scroll_wheel_velocity])
    }
}

impl Ui {
    pub fn scroll_rect(&self, c: CompId) -> &ScrollRect {
        match &self.comp(c).kind {
            Kind::ScrollRect(scroll_rect) => scroll_rect,
            _ => panic!("component {c:?} is not a ScrollRect"),
        }
    }

    pub fn scroll_rect_mut(&mut self, c: CompId) -> &mut ScrollRect {
        match &mut self.comp_mut(c).kind {
            Kind::ScrollRect(scroll_rect) => scroll_rect,
            _ => panic!("component {c:?} is not a ScrollRect"),
        }
    }

    /// port: ScrollRect.get_viewRect
    pub(crate) fn scroll_view_rect(&mut self, c: CompId) -> NodeId {
        let s = self.scroll_rect(c);
        let view_rect = s.view_rect.or(s.viewport).unwrap_or(c.node);
        self.scroll_rect_mut(c).view_rect = Some(view_rect);
        view_rect
    }

    /// port: ScrollRect.IsActive
    pub(crate) fn scroll_is_active(&self, c: CompId) -> bool {
        self.is_active_and_enabled(c) && self.scroll_rect(c).content.is_some()
    }

    /// port: ScrollRect.SetDirty
    pub(crate) fn scroll_set_dirty(&mut self, c: CompId) {
        if self.scroll_is_active(c) {
            self.mark_layout_for_rebuild(c.node);
        }
    }

    /// port: ScrollRect.SetDirtyCaching
    pub(crate) fn scroll_set_dirty_caching(&mut self, c: CompId) {
        if self.scroll_is_active(c) {
            self.register_canvas_element_for_layout_rebuild(CanvasElement::ScrollRect(c));
            self.mark_layout_for_rebuild(c.node);
            self.scroll_rect_mut(c).view_rect = None;
        }
    }

    /// port: ScrollRect.OnEnable
    pub(crate) fn scroll_on_enable(&mut self, c: CompId) {
        let s = self.scroll_rect(c);
        for (axis, enabled) in [(0, s.horizontal), (1, s.vertical)] {
            if let Some(scrollbar) = self.scroll_rect(c).scrollbars[axis].filter(|_| enabled) {
                self.scrollbar_mut(scrollbar).listeners.push((c, axis));
            }
        }
        self.register_canvas_element_for_layout_rebuild(CanvasElement::ScrollRect(c));
        self.scroll_set_dirty(c);
    }

    /// port: ScrollRect.OnDisable
    pub(crate) fn scroll_on_disable(&mut self, c: CompId) {
        self.unregister_canvas_element_for_rebuild(CanvasElement::ScrollRect(c));
        for axis in 0..2 {
            if let Some(scrollbar) = self.scroll_rect(c).scrollbars[axis] {
                self.scrollbar_mut(scrollbar).listeners.retain(|&listener| listener != (c, axis));
            }
        }
        let s = self.scroll_rect_mut(c);
        s.drag.dragging = false;
        s.scrolling = false;
        s.has_rebuilt_layout = false;
        s.velocity = [0.0; 2];
        self.mark_layout_for_rebuild(c.node);
    }

    /// port: ScrollRect.EnsureLayoutHasRebuilt
    pub(crate) fn scroll_ensure_layout_has_rebuilt(&mut self, c: CompId) {
        if !self.scroll_rect(c).has_rebuilt_layout && !self.performing_layout_update {
            self.perform_update();
        }
    }

    /// port: ScrollRect.StopMovement
    pub fn scroll_stop_movement(&mut self, c: CompId) {
        self.scroll_rect_mut(c).velocity = [0.0; 2];
    }

    /// port: ScrollRect.OnScroll — `scroll_delta` is the event's `scrollDelta`.
    pub fn scroll_on_scroll(&mut self, c: CompId, mut scroll_delta: Vec2) {
        if !self.scroll_is_active(c) {
            return;
        }
        self.scroll_ensure_layout_has_rebuilt(c);
        self.scroll_update_bounds(c);
        let tuning = self.scroll_tuning;
        let s = self.scroll_rect_mut(c);
        if !s.scrolling_needed(0) && !s.scrolling_needed(1) {
            return;
        }
        scroll_delta[1] *= -1.0;
        if s.vertical && !s.horizontal {
            if mathf::abs(scroll_delta[0]) > mathf::abs(scroll_delta[1]) {
                scroll_delta[1] = scroll_delta[0];
            }
            scroll_delta[0] = 0.0;
        }
        if s.horizontal && !s.vertical {
            if mathf::abs(scroll_delta[1]) > mathf::abs(scroll_delta[0]) {
                scroll_delta[0] = scroll_delta[1];
            }
            scroll_delta[1] = 0.0;
        }
        for (axis, delta) in scroll_delta.iter_mut().enumerate() {
            if !s.scrolling_needed(axis) {
                *delta = 0.0;
            }
        }
        let d = tuning.global_sensitivity * tuning.scroll_speed;
        s.velocity = [s.velocity[0] + scroll_delta[0] * d, s.velocity[1] + scroll_delta[1] * d];
        if tuning.scroll_max_velocity > 0.0 {
            s.velocity = s.velocity.map(|v| mathf::clamp(v, -tuning.scroll_max_velocity, tuning.scroll_max_velocity));
        }
        s.scroll_wheel_velocity = true;
        s.scrolling = true;
        self.scroll_update_bounds(c);
    }
}
