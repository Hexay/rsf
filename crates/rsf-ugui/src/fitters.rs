//! LayoutElement, ContentSizeFitter, AspectRatioFitter. `DrivenRectTransformTracker` is an empty struct in a player build: its calls are dropped.

use crate::tree::{CompId, Kind, Ui, Vec2};
use crate::utility::Property;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutElement {
    pub ignore_layout: bool,
    pub min_width: f32,
    pub min_height: f32,
    pub preferred_width: f32,
    pub preferred_height: f32,
    pub flexible_width: f32,
    pub flexible_height: f32,
    pub layout_priority: i32,
}

impl Default for LayoutElement {
    fn default() -> Self {
        Self { ignore_layout: false, min_width: -1.0, min_height: -1.0, preferred_width: -1.0, preferred_height: -1.0, flexible_width: -1.0, flexible_height: -1.0, layout_priority: 1 }
    }
}

impl LayoutElement {
    pub(crate) fn property(&self, property: Property) -> f32 {
        match property {
            Property::MinWidth => self.min_width,
            Property::PreferredWidth => self.preferred_width,
            Property::FlexibleWidth => self.flexible_width,
            Property::MinHeight => self.min_height,
            Property::PreferredHeight => self.preferred_height,
            Property::FlexibleHeight => self.flexible_height,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FitMode {
    #[default]
    Unconstrained,
    MinSize,
    PreferredSize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContentSizeFitter {
    pub horizontal_fit: FitMode,
    pub vertical_fit: FitMode,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AspectMode {
    #[default]
    None,
    WidthControlsHeight,
    HeightControlsWidth,
    FitInParent,
    EnvelopeParent,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AspectRatioFitter {
    pub aspect_mode: AspectMode,
    pub aspect_ratio: f32,
    pub(crate) does_parent_exist: bool,
}

impl Default for AspectRatioFitter {
    fn default() -> Self {
        Self { aspect_mode: AspectMode::None, aspect_ratio: 1.0, does_parent_exist: false }
    }
}

impl Ui {
    /// port: LayoutElement.SetDirty
    pub(crate) fn element_set_dirty(&mut self, c: CompId) {
        if self.is_active_and_enabled(c) {
            self.mark_layout_for_rebuild(c.node);
        }
    }

    /// port: ContentSizeFitter.SetDirty
    pub(crate) fn fitter_set_dirty(&mut self, c: CompId) {
        if self.is_active_and_enabled(c) {
            self.mark_layout_for_rebuild(c.node);
        }
    }

    /// port: ContentSizeFitter.HandleSelfFittingAlongAxis
    pub(crate) fn handle_self_fitting_along_axis(&mut self, c: CompId, axis: usize) {
        let Kind::ContentSizeFitter(fitter) = self.comp(c).kind else { panic!("component {c:?} is not a ContentSizeFitter") };
        match if axis == 0 { fitter.horizontal_fit } else { fitter.vertical_fit } {
            FitMode::Unconstrained => {}
            FitMode::MinSize => {
                let size = self.get_min_size(c.node, axis);
                self.set_size_with_current_anchors(c.node, axis, size);
            }
            FitMode::PreferredSize => {
                let size = self.get_preferred_size(c.node, axis);
                self.set_size_with_current_anchors(c.node, axis, size);
            }
        }
    }

    fn aspect(&self, c: CompId) -> AspectRatioFitter {
        match self.comp(c).kind {
            Kind::AspectRatioFitter(a) => a,
            _ => panic!("component {c:?} is not an AspectRatioFitter"),
        }
    }

    /// port: AspectRatioFitter.OnEnable
    /// port: AspectRatioFitter.OnTransformParentChanged
    pub(crate) fn aspect_note_parent_and_update_rect(&mut self, c: CompId) {
        let does_parent_exist = self.nodes[c.node].parent.is_some();
        if let Kind::AspectRatioFitter(a) = &mut self.comp_mut(c).kind {
            a.does_parent_exist = does_parent_exist;
        }
        self.aspect_update_rect(c);
    }

    /// port: AspectRatioFitter.Start
    pub(crate) fn aspect_start(&mut self, c: CompId) {
        if !self.is_component_valid_on_object(c) || !self.is_aspect_mode_valid(c) {
            self.set_enabled(c, false);
        }
    }

    /// port: AspectRatioFitter.UpdateRect — also its SetDirty, which only calls this.
    pub(crate) fn aspect_update_rect(&mut self, c: CompId) {
        if !self.is_active_and_enabled(c) || !self.is_component_valid_on_object(c) {
            return;
        }
        let rect_transform = c.node;
        match self.aspect(c).aspect_mode {
            AspectMode::None => {}
            AspectMode::HeightControlsWidth => {
                let size = self.rect(rect_transform).height * self.aspect(c).aspect_ratio;
                self.set_size_with_current_anchors(rect_transform, 0, size);
            }
            AspectMode::WidthControlsHeight => {
                let size = self.rect(rect_transform).width / self.aspect(c).aspect_ratio;
                self.set_size_with_current_anchors(rect_transform, 1, size);
            }
            AspectMode::FitInParent | AspectMode::EnvelopeParent => {
                if !self.aspect(c).does_parent_exist {
                    return;
                }
                self.set_anchor_min(rect_transform, [0.0, 0.0]);
                self.set_anchor_max(rect_transform, [1.0, 1.0]);
                self.set_anchored_position(rect_transform, [0.0, 0.0]);
                let mut zero: Vec2 = [0.0, 0.0];
                let parent_size = self.parent_size(rect_transform);
                let aspect = self.aspect(c);
                if (parent_size[1] * aspect.aspect_ratio < parent_size[0]) ^ (aspect.aspect_mode == AspectMode::FitInParent) {
                    zero[1] = self.get_size_delta_to_produce_size(c, parent_size[0] / aspect.aspect_ratio, 1);
                } else {
                    zero[0] = self.get_size_delta_to_produce_size(c, parent_size[1] * aspect.aspect_ratio, 0);
                }
                self.set_size_delta(rect_transform, zero);
            }
        }
    }

    /// port: AspectRatioFitter.GetSizeDeltaToProduceSize
    fn get_size_delta_to_produce_size(&self, c: CompId, size: f32, axis: usize) -> f32 {
        let rt = &self.nodes[c.node].rt;
        size - self.parent_size(c.node)[axis] * (rt.anchor_max[axis] - rt.anchor_min[axis])
    }

    /// port: AspectRatioFitter.IsComponentValidOnObject
    fn is_component_valid_on_object(&self, _c: CompId) -> bool {
        // TODO: false on a root, non-world-space Canvas object once Canvas is a component of this tree.
        true
    }

    /// port: AspectRatioFitter.IsAspectModeValid
    fn is_aspect_mode_valid(&self, c: CompId) -> bool {
        let aspect = self.aspect(c);
        aspect.does_parent_exist || !matches!(aspect.aspect_mode, AspectMode::EnvelopeParent | AspectMode::FitInParent)
    }
}
