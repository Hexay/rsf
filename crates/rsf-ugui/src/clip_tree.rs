//! Clipping driven from the tree: RectMask2D, graphic, Canvas and CanvasGroup components keep `Ui::clip`
//! (clipping.rs, keyed by node) in step, and the canvas update runs `ClipperRegistry.Cull`.
//! A Canvas's render mode is read once, when its node is added.

use crate::clipping::{ClipCanvas, ClipGroup, Clippable, Clipping, RectMask2D};
use crate::tree::{CompId, Component, Kind, NodeId, Ui};
use crate::vertex_helper::Vec4;

impl Ui {
    /// Runs `f` on the clip tables beside the tree, then tells each graphic whose cull flipped.
    fn with_clip<R>(&mut self, f: impl FnOnce(&mut Clipping, &Ui) -> R) -> R {
        let mut clip = std::mem::take(&mut self.clip);
        let result = f(&mut clip, self);
        let changed = std::mem::take(&mut clip.cull_changed);
        self.clip = clip;
        for node in changed {
            if let Some(graphic) = self.graphic_on(node) {
                self.graphic_on_culling_changed(graphic);
            }
        }
        result
    }

    /// A component joins a node: its clip state exists from here on, inactive until its OnEnable.
    pub(crate) fn clip_note_component(&mut self, node: NodeId, component: &Component) {
        match &component.kind {
            Kind::Canvas(canvas) => drop(self.clip.canvases.insert(node, ClipCanvas { screen_space: !canvas.world_space, override_sorting: false })),
            Kind::RectMask2D(mask) => drop(self.clip.masks.insert(node, RectMask2D { enabled: false, ..mask.clone() })),
            Kind::Graphic(_) => drop(self.clip.graphics.insert(node, Clippable { enabled: false, ..Clippable::default() })),
            _ => {}
        }
    }

    /// port: RectMask2D.OnEnable
    /// port: RectMask2D.OnDisable
    pub(crate) fn rect_mask_set_active(&mut self, c: CompId, value: bool) {
        self.with_clip(|clip, ui| clip.set_mask_enabled(ui, c.node, value));
    }

    /// port: RectMask2D.OnTransformParentChanged
    pub(crate) fn rect_mask_on_transform_parent_changed(&mut self, c: CompId) {
        self.clip.mask_hierarchy_changed(c.node);
    }

    /// `RectMask2D.padding = value`
    pub fn rect_mask_set_padding(&mut self, c: CompId, value: Vec4) {
        self.with_clip(|clip, ui| clip.set_padding(ui, c.node, value));
    }

    /// `RectMask2D.softness = value`
    pub fn rect_mask_set_softness(&mut self, c: CompId, value: [i32; 2]) {
        self.with_clip(|clip, ui| clip.set_softness(ui, c.node, value));
    }

    /// `RectMask2D.UpdateClipSoftness()`
    pub fn rect_mask_update_clip_softness(&mut self, c: CompId) {
        self.with_clip(|clip, ui| clip.update_clip_softness(ui, c.node));
    }

    /// `MaskableGraphic.UpdateClipParent` with the component's state as it is now.
    pub(crate) fn graphic_update_clip_parent(&mut self, c: CompId) {
        let (active, maskable) = (self.is_active_and_enabled(c), self.graphic(c).maskable);
        self.with_clip(|clip, ui| {
            let state = clip.graphics.get_mut(&c.node).unwrap();
            (state.enabled, state.maskable) = (active, maskable);
            clip.update_clip_parent(ui, c.node);
        });
    }

    /// `ClipperRegistry.Cull` over the tree's masks; CanvasGroups are read as they are now.
    pub fn clipper_registry_cull(&mut self) {
        if !self.clip.masks.values().any(|mask| mask.enabled) {
            return;
        }
        let mut groups = std::mem::take(&mut self.clip.groups);
        groups.clear();
        for (node, n) in self.nodes.iter().enumerate() {
            for component in &n.components {
                if let Kind::CanvasGroup(group) = &component.kind {
                    groups.insert(node, ClipGroup { enabled: component.enabled, alpha: group.alpha, ignore_parent_groups: group.ignore_parent_groups });
                }
            }
        }
        self.clip.groups = groups;
        let has_moved = !self.renderers_still;
        self.with_clip(|clip, ui| clip.cull_all(ui, has_moved));
    }
}
