//! FlexElementBase, its child enumerator and FlexLayoutManager's queue.

use rsf_unity::mathf;

use crate::style::{FlexLength, FlexUnit};
use crate::tree::{Axis, Kind, NodeId, Tree, Vec2};

/// port: FlexElementBase.CalculateLengthValue
pub(crate) fn calculate_length_value(length: FlexLength, fill_value: f32, default_value: f32) -> f32 {
    if !length.has_value {
        return default_value;
    }
    if length.unit != FlexUnit::Percent {
        return length.value;
    }
    length.value / 100.0 * fill_value
}

impl Tree {
    /// port: FlexElementBase.PerformLayout
    pub fn perform_layout(&mut self, id: NodeId) {
        let rect = self.rect_size(id);
        let width = rect.x;
        let height = rect.y;
        let base = self.base(id);
        // FlexUtility.IsPrefabRoot is `false` outside the editor.
        let flag2 = base.is_absolute && base.auto_size_x;
        let flag3 = base.is_absolute && base.auto_size_y;
        self.measure_horizontal(id);
        let base = self.base(id);
        let (w, h) = (if flag2 { base.pref_width } else { width }, if flag3 { base.pref_height } else { height });
        self.layout_horizontal(id, w, h);
        self.measure_vertical(id);
        let base = self.base(id);
        let (w, h) = (if flag2 { base.pref_width } else { width }, if flag3 { base.pref_height } else { height });
        self.layout_vertical(id, w, h);
        self.base_mut(id).is_doing_layout = true;
        if flag2 {
            let pref_width = self.base(id).pref_width;
            self.set_size_with_current_anchors(id, Axis::Horizontal, pref_width);
        }
        if flag3 {
            let pref_height = self.base(id).pref_height;
            self.set_size_with_current_anchors(id, Axis::Vertical, pref_height);
        }
        self.base_mut(id).is_doing_layout = false;
    }

    /// port: FlexElementBase.SetLayoutDirty
    pub(crate) fn element_set_layout_dirty(&mut self, id: NodeId, force: bool) {
        if force || (!self.base(id).is_doing_layout && self.is_active_and_enabled(id)) {
            self.base_mut(id).is_dirty = true;
            match self.flex_parent(id) {
                Some(parent) if !self.base(id).is_absolute => self.set_layout_dirty(parent, force),
                _ => self.enqueue_layout(id),
            }
        }
    }

    /// port: FlexElementBase.Facepunch.Flexbox.IFlexNode.SetupTransform
    pub(crate) fn element_setup_transform(&mut self, id: NodeId) {
        if !self.base(id).is_absolute {
            self.setup_item_transform(id);
        }
    }

    /// The pivot/anchor reset all three SetupTransform bodies share (localRotation isn't modelled).
    pub(crate) fn setup_item_transform(&mut self, id: NodeId) {
        self.nodes[id].rt.pivot = Vec2::new(0.0, 1.0);
        self.rect_changed(id);
        self.nodes[id].rt.anchor_min = Vec2::new(0.0, 1.0);
        self.rect_changed(id);
        self.nodes[id].rt.anchor_max = Vec2::new(0.0, 1.0);
        self.rect_changed(id);
    }

    /// port: FlexElementBase.OnRectTransformDimensionsChange
    pub(crate) fn on_rect_transform_dimensions_change(&mut self, id: NodeId) {
        match self.flex(id).kind {
            Kind::Element(..) | Kind::Columns(..) => self.element_set_layout_dirty(id, false),
            Kind::Text(_) => {
                if self.text.rect_changed(id, self.rect_size(id), self.nodes[id].rt.pivot) {
                    self.text_set_layout_dirty(id);
                }
            }
            Kind::AspectRatio(_) => {}
        }
    }

    /// port: FlexElementBase.Facepunch.Flexbox.IFlexNode.MeasureHorizontal
    pub(crate) fn element_measure_horizontal(&mut self, id: NodeId) {
        let reversed = match &self.flex(id).kind {
            Kind::Element(_, el) => el.is_reversed(),
            _ => false,
        };
        let children = self.flex_children(id, reversed);
        for &item in &children {
            self.setup_transform(item);
        }
        self.base_mut(id).children = children;
        match self.flex(id).kind {
            Kind::Element(..) => self.element_measure_horizontal_impl(id),
            _ => self.columns_measure_horizontal_impl(id),
        }
    }

    /// port: FlexElementBase.Facepunch.Flexbox.IFlexNode.LayoutHorizontal
    pub(crate) fn element_layout_horizontal(&mut self, id: NodeId, max_width: f32, max_height: f32) {
        self.base_mut(id).is_doing_layout = true;
        match self.flex(id).kind {
            Kind::Element(..) => self.element_layout_horizontal_impl(id, max_width, max_height),
            _ => self.columns_layout_horizontal_impl(id, max_width, max_height),
        }
        self.base_mut(id).is_doing_layout = false;
    }

    /// port: FlexElementBase.Facepunch.Flexbox.IFlexNode.MeasureVertical
    pub(crate) fn element_measure_vertical(&mut self, id: NodeId) {
        match self.flex(id).kind {
            Kind::Element(..) => self.element_measure_vertical_impl(id),
            _ => self.columns_measure_vertical_impl(id),
        }
    }

    /// port: FlexElementBase.Facepunch.Flexbox.IFlexNode.LayoutVertical
    pub(crate) fn element_layout_vertical(&mut self, id: NodeId, max_width: f32, max_height: f32) {
        self.base_mut(id).is_doing_layout = true;
        match self.flex(id).kind {
            Kind::Element(..) => self.element_layout_vertical_impl(id, max_width, max_height),
            _ => self.columns_layout_vertical_impl(id, max_width, max_height),
        }
        let base = self.base_mut(id);
        base.is_dirty = false;
        base.is_doing_layout = false;
    }

    /// port: FlexElementBase.Facepunch.Flexbox.IFlexNode.GetPreferredSize
    pub(crate) fn element_get_preferred_size(&self, id: NodeId) -> (f32, f32) {
        let base = self.base(id);
        let item = self.item(id);
        let preferred_width = mathf::clamp(
            base.override_preferred_width.get_or_default(base.pref_width),
            item.min_width.get_value_or_default(0.0),
            item.max_width.get_value_or_default(f32::INFINITY),
        );
        let preferred_height = mathf::clamp(
            base.override_preferred_height.get_or_default(base.pref_height),
            item.min_height.get_value_or_default(0.0),
            item.max_height.get_value_or_default(f32::INFINITY),
        );
        (preferred_width, preferred_height)
    }

    /// port: FlexChildEnumerator.MoveNext — the whole walk: active, non-absolute flex children in (reversed) sibling order.
    fn flex_children(&self, id: NodeId, reversed: bool) -> Vec<NodeId> {
        let pick = |&&c: &&NodeId| self.nodes[c].flex.is_some() && self.is_active(c) && !self.is_absolute(c);
        let siblings = &self.nodes[id].children;
        if reversed { siblings.iter().rev().filter(pick).copied().collect() } else { siblings.iter().filter(pick).copied().collect() }
    }

    /// port: FlexLayoutManager.EnqueueLayout — the client's body: the server DLL returns first (`IsServerEnvironment`), so no vector judges the queue.
    pub(crate) fn enqueue_layout(&mut self, element: NodeId) {
        // TODO: ActiveScopedUpdates (FlexScopedUpdate) once a caller needs scoped updates.
        if !self.dirty_elements.contains(&element) {
            self.dirty_elements.push(element);
        }
    }

    /// port: FlexLayoutManager.LayoutImmediate
    pub fn layout_immediate(&mut self, element: NodeId) {
        if self.base(element).is_absolute {
            self.dirty_elements.retain(|&e| e != element);
            self.perform_layout(element);
        }
    }

    /// port: FlexLayoutManager.FlushQueue
    pub fn flush_queue(&mut self) {
        if self.dirty_elements.is_empty() {
            return;
        }
        for updating_element in std::mem::take(&mut self.dirty_elements) {
            self.perform_layout(updating_element);
        }
    }
}
