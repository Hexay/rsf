//! ScrollRect as a canvas element and layout controller: the cached scrollbar data, the viewport it
//! resizes when a scrollbar auto-hides, the scrollbars' size, value, rect and visibility.

use rsf_unity::mathf;

use crate::rebuild::LayoutException;
use crate::scroll_rect::ScrollbarVisibility;
use crate::tree::{CompId, NodeId, Ui, Vec2};

impl Ui {
    /// port: ScrollRect.Rebuild — `executing`: 0 = Prelayout, 2 = PostLayout.
    pub(crate) fn scroll_rebuild(&mut self, c: CompId, executing: i32) {
        if executing == 0 {
            self.scroll_update_cached_data(c);
        }
        if executing == 2 {
            self.scroll_update_bounds(c);
            self.scroll_update_scrollbars(c, [0.0; 2]);
            self.scroll_update_prev_data(c);
            self.scroll_rect_mut(c).has_rebuilt_layout = true;
        }
    }

    /// port: ScrollRect.UpdateCachedData
    fn scroll_update_cached_data(&mut self, c: CompId) {
        let transform = Some(c.node);
        let rects = self.scroll_rect(c).scrollbars.map(|scrollbar| scrollbar.map(|s| s.node));
        let view_rect = self.scroll_view_rect(c);
        let num = self.nodes[view_rect].parent == transform;
        let flag = rects[0].is_none_or(|rect| self.nodes[rect].parent == transform);
        let flag2 = rects[1].is_none_or(|rect| self.nodes[rect].parent == transform);
        let flag3 = num && flag && flag2;
        let visibility = self.scroll_rect(c).scrollbar_visibility;
        let slider_expand = [0, 1].map(|axis| flag3 && rects[axis].is_some() && visibility[axis] == ScrollbarVisibility::AutoHideAndExpandViewport);
        let slider_extent = [rects[0].map_or(0.0, |rect| self.rect(rect).height), rects[1].map_or(0.0, |rect| self.rect(rect).width)];
        let s = self.scroll_rect_mut(c);
        s.scrollbar_rects = rects;
        s.slider_expand = slider_expand;
        s.slider_extent = slider_extent;
    }

    /// `viewRect.sizeDelta = …` with one axis replaced by `-(scrollbar extent + spacing)` of the other axis' scrollbar.
    fn scroll_shrink_view(&mut self, c: CompId, axis: usize) {
        let s = self.scroll_rect(c);
        let value = -(s.slider_extent[1 - axis] + s.scrollbar_spacing[1 - axis]);
        let view_rect = self.scroll_view_rect(c);
        let mut size_delta = self.nodes[view_rect].rt.size_delta;
        size_delta[axis] = value;
        self.set_size_delta(view_rect, size_delta);
    }

    /// port: ScrollRect.SetLayoutHorizontal
    pub(crate) fn scroll_set_layout_horizontal(&mut self, c: CompId) -> Result<(), LayoutException> {
        self.scroll_update_cached_data(c);
        let [h_slider_expand, v_slider_expand] = self.scroll_rect(c).slider_expand;
        if h_slider_expand || v_slider_expand {
            let view_rect = self.scroll_view_rect(c);
            self.set_anchor_min(view_rect, [0.0; 2]);
            self.set_anchor_max(view_rect, [1.0; 2]);
            self.set_size_delta(view_rect, [0.0; 2]);
            self.set_anchored_position(view_rect, [0.0; 2]);
            self.force_rebuild_layout_immediate(self.scroll_rect(c).content.ok_or(LayoutException::NullReference)?)?;
            self.scroll_read_bounds(c);
        }
        if v_slider_expand && self.scroll_rect(c).scrolling_needed(1) {
            self.scroll_shrink_view(c, 0);
            self.force_rebuild_layout_immediate(self.scroll_rect(c).content.ok_or(LayoutException::NullReference)?)?;
            self.scroll_read_bounds(c);
        }
        if h_slider_expand && self.scroll_rect(c).scrolling_needed(0) {
            self.scroll_shrink_view(c, 1);
            self.scroll_read_bounds(c);
        }
        let view_rect = self.scroll_view_rect(c);
        let size_delta = self.nodes[view_rect].rt.size_delta;
        if v_slider_expand && self.scroll_rect(c).scrolling_needed(1) && size_delta[0] == 0.0 && size_delta[1] < 0.0 {
            self.scroll_shrink_view(c, 0);
        }
        Ok(())
    }

    /// port: ScrollRect.SetLayoutVertical
    pub(crate) fn scroll_set_layout_vertical(&mut self, c: CompId) {
        self.scroll_update_scrollbar_layout(c);
        self.scroll_read_bounds(c);
    }

    /// port: ScrollRect.UpdateScrollbarVisibility
    pub(crate) fn scroll_update_scrollbar_visibility(&mut self, c: CompId) {
        for axis in [1, 0] {
            let s = self.scroll_rect(c);
            let axis_enabled = if axis == 0 { s.horizontal } else { s.vertical };
            self.update_one_scrollbar_visibility(s.scrolling_needed(axis), axis_enabled, s.scrollbar_visibility[axis], s.scrollbars[axis]);
        }
    }

    /// port: ScrollRect.UpdateOneScrollbarVisibility
    fn update_one_scrollbar_visibility(&mut self, x_scrolling_needed: bool, x_axis_enabled: bool, scrollbar_visibility: ScrollbarVisibility, scrollbar: Option<CompId>) {
        let Some(scrollbar) = scrollbar else { return };
        let wanted = if scrollbar_visibility == ScrollbarVisibility::Permanent { x_axis_enabled } else { x_scrolling_needed };
        if self.nodes[scrollbar.node].active_self != wanted {
            self.set_active(scrollbar.node, wanted);
        }
    }

    /// port: ScrollRect.UpdateScrollbarLayout — per scrollbar axis: stretched along it, shortened by the other scrollbar when that one shows.
    fn scroll_update_scrollbar_layout(&mut self, c: CompId) {
        for axis in 0..2 {
            let s = self.scroll_rect(c);
            // C# throws when the cached rect is missing.
            let (true, Some(_), Some(rect)) = (s.slider_expand[1 - axis], s.scrollbars[axis], s.scrollbar_rects[axis]) else { continue };
            let with = |mut v: Vec2, value: f32| {
                v[axis] = value;
                v
            };
            self.set_anchor_min(rect, with(self.nodes[rect].rt.anchor_min, 0.0));
            self.set_anchor_max(rect, with(self.nodes[rect].rt.anchor_max, 1.0));
            self.set_anchored_position(rect, with(self.nodes[rect].rt.anchored_position, 0.0));
            let s = self.scroll_rect(c);
            let value = if s.scrolling_needed(1 - axis) { -(s.slider_extent[1 - axis] + s.scrollbar_spacing[1 - axis]) } else { 0.0 };
            self.set_size_delta(rect, with(self.nodes[rect].rt.size_delta, value));
        }
    }

    /// port: ScrollRect.UpdateScrollbars
    pub(crate) fn scroll_update_scrollbars(&mut self, c: CompId, offset: Vec2) {
        for (axis, offset) in offset.into_iter().enumerate() {
            let s = self.scroll_rect(c);
            let Some(scrollbar) = s.scrollbars[axis].filter(|&scrollbar| !self.scrollbar(scrollbar).drag.is_dragging) else { continue };
            let content = s.content_bounds.size()[axis];
            let size = if content > 0.0 { mathf::clamp01((s.view_bounds.size()[axis] - mathf::abs(offset)) / content) } else { 1.0 };
            self.scrollbar_set_size(scrollbar, size);
            let value = self.scroll_normalized_position(c, axis);
            self.scrollbar_set_value_without_notify(scrollbar, value);
        }
    }

    /// port: ScrollRect.set_viewport
    pub fn scroll_set_viewport(&mut self, c: CompId, value: Option<NodeId>) {
        self.scroll_rect_mut(c).viewport = value;
        self.scroll_set_dirty_caching(c);
    }

    /// port: ScrollRect.set_horizontalScrollbar
    /// port: ScrollRect.set_verticalScrollbar
    pub fn scroll_set_scrollbar(&mut self, c: CompId, axis: usize, value: Option<CompId>) {
        if let Some(old) = self.scroll_rect(c).scrollbars[axis] {
            self.scrollbar_mut(old).listeners.retain(|&listener| listener != (c, axis));
        }
        let s = self.scroll_rect_mut(c);
        s.scrollbars[axis] = value;
        let enabled = if axis == 0 { s.horizontal } else { s.vertical };
        if let Some(scrollbar) = value.filter(|_| enabled) {
            self.scrollbar_mut(scrollbar).listeners.push((c, axis));
        }
        self.scroll_set_dirty_caching(c);
    }

    /// port: ScrollRect.set_horizontalScrollbarVisibility
    /// port: ScrollRect.set_verticalScrollbarVisibility
    pub fn scroll_set_scrollbar_visibility(&mut self, c: CompId, axis: usize, value: ScrollbarVisibility) {
        self.scroll_rect_mut(c).scrollbar_visibility[axis] = value;
        self.scroll_set_dirty_caching(c);
    }

    /// port: ScrollRect.set_horizontalScrollbarSpacing
    /// port: ScrollRect.set_verticalScrollbarSpacing
    pub fn scroll_set_scrollbar_spacing(&mut self, c: CompId, axis: usize, value: f32) {
        self.scroll_rect_mut(c).scrollbar_spacing[axis] = value;
        self.scroll_set_dirty(c);
    }
}
