//! `IFlexNode` dispatch over the four component classes, and the two leaf classes.

use rsf_unity::mathf;

use crate::style::FlexUnit;
use crate::tree::{Kind, NodeId, Tree, Vec2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlexAspectRatio {
    pub aspect_ratio: Vec2,
    pub preferred_width: f32,
    pub preferred_height: f32,
}

impl Default for FlexAspectRatio {
    fn default() -> Self {
        Self { aspect_ratio: Vec2::new(16.0, 9.0), preferred_width: 0.0, preferred_height: 0.0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlexText {
    /// Rust.UI's RustFlexText: the same node over RustText, with its own horizontal measure.
    pub rust: bool,
    pub is_dirty: bool,
    pub preferred_width: f32,
    pub preferred_height: f32,
}

impl Tree {
    /// What the player loop does to a freshly loaded hierarchy: OnEnable, parents first.
    pub fn activate(&mut self) {
        for node in &mut self.nodes {
            node.live = true;
        }
        let mut stack: Vec<NodeId> = (0..self.nodes.len()).rev().filter(|&n| self.nodes[n].parent.is_none()).collect();
        while let Some(id) = stack.pop() {
            if !self.active_in_hierarchy(id) {
                continue;
            }
            if self.nodes[id].flex.as_ref().is_some_and(|f| f.enabled) {
                self.on_enable(id);
            }
            stack.extend(self.nodes[id].children.iter().rev());
        }
    }

    /// port: FlexElementBase.OnEnable
    /// port: FlexAspectRatio.OnEnable
    /// port: FlexText.OnEnable
    fn on_enable(&mut self, id: NodeId) {
        match self.flex(id).kind {
            Kind::Element(..) | Kind::Columns(..) => self.element_set_layout_dirty(id, true),
            Kind::AspectRatio(_) => self.aspect_set_layout_dirty(id),
            Kind::Text(_) => self.text_set_layout_dirty(id),
        }
    }

    /// `IFlexNode.SetLayoutDirty(force)`.
    /// port: FlexAspectRatio.Facepunch.Flexbox.IFlexNode.SetLayoutDirty
    /// port: FlexText.Facepunch.Flexbox.IFlexNode.SetLayoutDirty
    pub fn set_layout_dirty(&mut self, id: NodeId, force: bool) {
        match self.flex(id).kind {
            Kind::Element(..) | Kind::Columns(..) => self.element_set_layout_dirty(id, force),
            Kind::AspectRatio(_) => {
                if force || self.is_active_and_enabled(id) {
                    self.aspect_set_layout_dirty(id);
                }
            }
            Kind::Text(_) => {
                if force || self.is_active_and_enabled(id) {
                    self.text_set_layout_dirty(id);
                }
            }
        }
    }

    /// port: FlexAspectRatio.SetLayoutDirty
    fn aspect_set_layout_dirty(&mut self, id: NodeId) {
        if let Some(parent) = self.flex_parent(id)
            && self.is_active(parent)
        {
            self.set_layout_dirty(parent, false);
        }
    }

    /// port: FlexText.SetLayoutDirty — TMP's own `SetLayoutDirty` (the base call) belongs to the text engine.
    pub(crate) fn text_set_layout_dirty(&mut self, id: NodeId) {
        if let Kind::Text(text) = self.kind_mut(id) {
            text.is_dirty = true;
        }
        self.aspect_set_layout_dirty(id);
    }

    /// `IFlexNode.IsActive`.
    pub(crate) fn is_active(&self, id: NodeId) -> bool {
        self.is_active_and_enabled(id)
    }

    /// `IFlexNode.IsAbsolute`.
    pub(crate) fn is_absolute(&self, id: NodeId) -> bool {
        match &self.flex(id).kind {
            Kind::Element(base, _) | Kind::Columns(base, _) => base.is_absolute,
            _ => false,
        }
    }

    /// `IFlexNode.IsDirty`.
    pub fn is_dirty(&self, id: NodeId) -> bool {
        match &self.flex(id).kind {
            Kind::Element(base, _) | Kind::Columns(base, _) => base.is_dirty,
            Kind::AspectRatio(_) => true,
            Kind::Text(text) => text.is_dirty,
        }
    }

    /// `IFlexNode.SetupTransform`.
    /// port: FlexAspectRatio.Facepunch.Flexbox.IFlexNode.SetupTransform
    /// port: FlexText.Facepunch.Flexbox.IFlexNode.SetupTransform
    pub(crate) fn setup_transform(&mut self, id: NodeId) {
        match self.flex(id).kind {
            Kind::Element(..) | Kind::Columns(..) => self.element_setup_transform(id),
            _ => self.setup_item_transform(id),
        }
    }

    /// `IFlexNode.MeasureHorizontal`.
    /// port: FlexAspectRatio.Facepunch.Flexbox.IFlexNode.MeasureHorizontal
    /// port: FlexText.Facepunch.Flexbox.IFlexNode.MeasureHorizontal
    pub(crate) fn measure_horizontal(&mut self, id: NodeId) {
        let item = self.item(id);
        match self.flex(id).kind {
            Kind::Element(..) | Kind::Columns(..) => self.element_measure_horizontal(id),
            Kind::AspectRatio(_) => {
                if let Kind::AspectRatio(aspect) = self.kind_mut(id) {
                    aspect.preferred_width = item.min_width.pixels_or(1.0);
                    aspect.preferred_height = item.min_height.pixels_or(1.0);
                }
            }
            Kind::Text(text) => {
                if text.rust && item.grow > 0 && item.max_width.has_value {
                    self.rust_text_measure_capped(id);
                    return;
                }
                let value_or_default = item.max_width.get_value_or_default(f32::INFINITY);
                self.text_measure(id, value_or_default);
            }
        }
    }

    /// `IFlexNode.MeasureVertical`.
    /// port: FlexAspectRatio.Facepunch.Flexbox.IFlexNode.MeasureVertical
    /// port: FlexText.Facepunch.Flexbox.IFlexNode.MeasureVertical
    pub(crate) fn measure_vertical(&mut self, id: NodeId) {
        let size_delta = self.nodes[id].rt.size_delta;
        match self.flex(id).kind {
            Kind::Element(..) | Kind::Columns(..) => self.element_measure_vertical(id),
            Kind::AspectRatio(_) => {
                if let Kind::AspectRatio(aspect) = self.kind_mut(id) {
                    let num = if aspect.aspect_ratio.x > 0.0 && aspect.aspect_ratio.y > 0.0 { aspect.aspect_ratio.x / aspect.aspect_ratio.y } else { 1.0 };
                    aspect.preferred_height = size_delta.x / num;
                }
            }
            Kind::Text(_) => self.text_measure(id, size_delta.x),
        }
    }

    /// port: RustFlexText.Facepunch.Flexbox.IFlexNode.MeasureHorizontal — the branch of a growing text with a maximum width.
    fn rust_text_measure_capped(&mut self, id: NodeId) {
        let item = self.item(id);
        let mut preferred_width = if item.max_width.unit == FlexUnit::Pixels { item.max_width.value } else { 0.0 };
        preferred_width = mathf::max(preferred_width, item.min_width.get_value_or_default(0.0));
        if let Kind::Text(text) = self.kind_mut(id) {
            text.preferred_width = preferred_width;
            text.preferred_height = 0.0;
        }
    }

    /// Both FlexText measures: only the width handed to `GetPreferredValues` differs.
    /// port: RustFlexText.Facepunch.Flexbox.IFlexNode.MeasureVertical
    fn text_measure(&mut self, id: NodeId, width: f32) {
        let item = self.item(id);
        let value_or_default = item.max_width.get_value_or_default(f32::INFINITY);
        let value_or_default2 = item.max_height.get_value_or_default(f32::INFINITY);
        let mut preferred_values = self.text.preferred_values(id, width, value_or_default2);
        if matches!(self.flex(id).kind, Kind::Text(text) if text.rust)
            && let Some(normal_spacing_offset) = self.text.normal_spacing_offset(id)
        {
            preferred_values.x += normal_spacing_offset;
        }
        if let Kind::Text(text) = self.kind_mut(id) {
            text.preferred_width = mathf::max(mathf::min(preferred_values.x, value_or_default), item.min_width.get_value_or_default(0.0));
            text.preferred_height = mathf::max(mathf::min(preferred_values.y, value_or_default2), item.min_height.get_value_or_default(0.0));
        }
    }

    /// `IFlexNode.LayoutHorizontal` (empty on both leaves).
    pub(crate) fn layout_horizontal(&mut self, id: NodeId, max_width: f32, max_height: f32) {
        if let Kind::Element(..) | Kind::Columns(..) = self.flex(id).kind {
            self.element_layout_horizontal(id, max_width, max_height);
        }
    }

    /// `IFlexNode.LayoutVertical`.
    /// port: FlexText.Facepunch.Flexbox.IFlexNode.LayoutVertical
    pub(crate) fn layout_vertical(&mut self, id: NodeId, max_width: f32, max_height: f32) {
        match self.kind_mut(id) {
            Kind::Element(..) | Kind::Columns(..) => self.element_layout_vertical(id, max_width, max_height),
            Kind::AspectRatio(_) => {}
            Kind::Text(text) => text.is_dirty = false,
        }
    }

    /// `IFlexNode.GetScale` (one body in all three classes).
    /// port: FlexElementBase.Facepunch.Flexbox.IFlexNode.GetScale
    pub(crate) fn get_scale(&self, id: NodeId) -> (f32, f32) {
        let local_scale = self.nodes[id].rt.local_scale;
        (local_scale.x, local_scale.y)
    }

    /// `IFlexNode.GetPreferredSize`.
    pub fn get_preferred_size(&self, id: NodeId) -> (f32, f32) {
        match &self.flex(id).kind {
            Kind::Element(..) | Kind::Columns(..) => self.element_get_preferred_size(id),
            Kind::AspectRatio(aspect) => (aspect.preferred_width, aspect.preferred_height),
            Kind::Text(text) => (text.preferred_width, text.preferred_height),
        }
    }
}
