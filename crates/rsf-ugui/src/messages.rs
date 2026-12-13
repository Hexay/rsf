//! The Unity messages `native` and `hierarchy` send, dispatched to each component's handler.

use crate::effects::MeshEffect;
use crate::rust_control::{Control, RustControl};
use crate::tree::{CompId, Kind, Ui};

// Unity's message names.
#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy)]
pub(crate) enum HierarchyMessage {
    BeforeTransformParentChanged,
    TransformParentChanged,
    TransformChildrenChanged,
}

impl Ui {
    pub(crate) fn awake(&mut self, c: CompId) {
        match self.comp(c).kind {
            Kind::RustLayout(_) => self.rust_layout_awake(c),
            ref kind if kind.is_selectable() => self.selectable_awake(c),
            _ => {}
        }
    }

    pub(crate) fn on_enable(&mut self, c: CompId) {
        match self.comp(c).kind {
            Kind::LayoutElement(_) => self.element_set_dirty(c),
            Kind::Group(_) => self.group_on_enable(c),
            // Unity logs what a message throws and goes on.
            Kind::RustLayout(_) => self.logged_exceptions += u32::from(self.rust_layout_do_layout(c).is_err()),
            Kind::ContentSizeFitter(_) => self.fitter_set_dirty(c),
            Kind::AspectRatioFitter(_) => self.aspect_note_parent_and_update_rect(c),
            Kind::RustLayoutOrder(_) => self.rust_layout_order_on_enable(c),
            Kind::Slider(_) => {
                self.selectable_on_enable(c);
                self.slider_on_enable(c);
            }
            Kind::Scrollbar(_) => {
                self.selectable_on_enable(c);
                self.scrollbar_on_enable(c);
            }
            Kind::Toggle(_) => self.toggle_on_enable(c),
            Kind::ToggleGroup(_) => self.ensure_valid_state(c),
            Kind::ScrollRect(_) => self.scroll_on_enable(c),
            Kind::Selectable(_) => self.selectable_on_enable(c),
            Kind::RustControl(_) => self.rust_control_apply_styles(c),
            Kind::Graphic(_) => self.graphic_on_enable(c),
            Kind::MeshEffect(MeshEffect::GraphicTransform(_)) => self.graphic_transform_set_vertices_dirty(c),
            Kind::MeshEffect(_) => self.mesh_effect_set_graphic_dirty(c),
            Kind::RectMask2D(_) => self.rect_mask_set_active(c, true),
            Kind::Mask(_) => self.mask_on_enable(c),
            Kind::Canvas(_) | Kind::CanvasGroup(_) | Kind::Text(_) | Kind::UiGradient(_) | Kind::RustStyler(_) | Kind::SelectProbe(_) => {}
            Kind::EventSystem(_) => self.event_system_on_enable(c),
        }
    }

    /// port: ContentSizeFitter.OnDisable
    /// port: AspectRatioFitter.OnDisable
    pub(crate) fn on_disable(&mut self, c: CompId) {
        match self.comp(c).kind {
            Kind::LayoutElement(_) => self.element_set_dirty(c),
            Kind::Group(_) => self.group_on_disable(c),
            Kind::ContentSizeFitter(_) | Kind::AspectRatioFitter(_) => self.mark_layout_for_rebuild(c.node),
            Kind::Toggle(_) => self.toggle_on_disable(c),
            Kind::ScrollRect(_) => self.scroll_on_disable(c),
            Kind::Selectable(_) | Kind::Slider(_) | Kind::Scrollbar(_) => self.selectable_on_disable(c),
            Kind::RustControl(RustControl { control: Control::Button(_), .. }) => self.rust_button_on_disable(c),
            Kind::Graphic(_) => self.graphic_on_disable(c),
            Kind::MeshEffect(MeshEffect::GraphicTransform(_)) => self.graphic_transform_set_vertices_dirty(c),
            Kind::MeshEffect(_) => self.mesh_effect_set_graphic_dirty(c),
            Kind::RectMask2D(_) => self.rect_mask_set_active(c, false),
            Kind::Mask(_) => self.mask_on_disable(c),
            Kind::EventSystem(_) => self.event_system_on_disable(c),
            _ => {}
        }
    }

    pub(crate) fn start(&mut self, c: CompId) {
        match self.comp(c).kind {
            Kind::AspectRatioFitter(_) => self.aspect_start(c),
            Kind::ToggleGroup(_) => self.ensure_valid_state(c),
            Kind::Toggle(_) => self.toggle_play_effect(c, true),
            _ => {}
        }
    }

    /// port: ContentSizeFitter.OnRectTransformDimensionsChange
    /// port: AspectRatioFitter.OnRectTransformDimensionsChange
    /// port: ScrollRect.OnRectTransformDimensionsChange
    pub(crate) fn on_rect_transform_dimensions_change(&mut self, c: CompId) {
        match self.comp(c).kind {
            Kind::Group(_) => self.group_on_rect_transform_dimensions_change(c),
            Kind::RustLayout(_) => self.rust_layout_set_dirty(c),
            Kind::ContentSizeFitter(_) => self.fitter_set_dirty(c),
            Kind::AspectRatioFitter(_) => self.aspect_update_rect(c),
            Kind::Slider(_) => self.slider_on_rect_transform_dimensions_change(c),
            Kind::Scrollbar(_) => self.scrollbar_on_rect_transform_dimensions_change(c),
            Kind::ScrollRect(_) => self.scroll_set_dirty(c),
            Kind::Graphic(_) => self.graphic_on_rect_transform_dimensions_change(c),
            Kind::Text(_) => {
                if let Some(measure) = self.text_measure.as_ref().filter(|_| self.active_in_hierarchy(c.node)) {
                    let rect = self.rect(c.node);
                    measure.rect_changed(c, [rect.width, rect.height], self.nodes[c.node].rt.pivot);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn late_update(&mut self, c: CompId) {
        if let Kind::ScrollRect(_) = self.comp(c).kind {
            self.scroll_late_update(c);
        }
    }

    pub(crate) fn on_child_rect_transform_dimensions_change(&mut self, c: CompId) {
        if let Kind::Group(_) = self.comp(c).kind {
            self.group_on_child_rect_transform_dimensions_change(c);
        }
    }

    /// port: LayoutElement.OnBeforeTransformParentChanged
    /// port: LayoutElement.OnTransformParentChanged
    /// port: LayoutGroup.OnTransformChildrenChanged
    /// port: RustLayout.OnTransformChildrenChanged
    /// port: Graphic.OnBeforeTransformParentChanged
    pub(crate) fn on_hierarchy_message(&mut self, c: CompId, message: HierarchyMessage) {
        use HierarchyMessage::*;
        match (message, &self.comp(c).kind) {
            (BeforeTransformParentChanged | TransformParentChanged, Kind::LayoutElement(_)) => self.element_set_dirty(c),
            (TransformParentChanged, Kind::RustLayout(_)) => self.rust_layout_awake(c),
            (BeforeTransformParentChanged, Kind::Graphic(_)) => self.mark_layout_for_rebuild(c.node),
            (TransformParentChanged, Kind::Graphic(_)) => self.graphic_on_transform_parent_changed(c),
            (TransformParentChanged, Kind::RectMask2D(_)) => self.rect_mask_on_transform_parent_changed(c),
            (TransformParentChanged, Kind::AspectRatioFitter(_)) => self.aspect_note_parent_and_update_rect(c),
            (TransformParentChanged, kind) if kind.is_selectable() => self.selectable_on_canvas_group_changed(c),
            (TransformChildrenChanged, Kind::Group(_)) => self.group_set_dirty(c),
            (TransformChildrenChanged, Kind::RustLayout(_)) => self.rust_layout_set_dirty(c),
            _ => {}
        }
    }
}
