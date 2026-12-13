//! RectMask2D clipping: which mask clips a graphic, the clip rect a chain of masks leaves, and what each
//! graphic's renderer is told (clip rect, softness, cull). State lives in a side table keyed by node, one
//! mask and one graphic a node at most. `enabled` is the component's `IsActive()`: clip_tree.rs keeps it
//! in step with the tree. Geometry and the native model it reads:
//! `clip_rects.rs`; the pass itself: clip_perform.rs.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use rsf_unity::mathf;

use crate::clip_rects::{graphic_root_canvas_rect, overlaps, parents};
use crate::tree::{NodeId, Rect, Ui, Vec2};
use crate::vertex_helper::Vec4;

#[derive(Clone, Debug)]
pub struct RectMask2D {
    pub enabled: bool,
    pub padding: Vec4,
    pub softness: [i32; 2],
    pub clippers: Vec<NodeId>,
    pub last_clip_rect_canvas_space: Rect,
    pub(crate) should_recalculate_clip_rects: bool,
    pub(crate) force_clip: bool,
    pub(crate) was_visible_last_frame: bool,
    pub(crate) maskable_targets: BTreeSet<NodeId>,
    /// `m_Canvas`, by node. A Cell: the `Canvas` getter fills it.
    pub(crate) canvas: Cell<Option<NodeId>>,
}

impl Default for RectMask2D {
    fn default() -> Self {
        Self { enabled: true, padding: [0.0; 4], softness: [0; 2], clippers: Vec::new(), last_clip_rect_canvas_space: Rect::default(), should_recalculate_clip_rects: false, force_clip: false, was_visible_last_frame: true, maskable_targets: BTreeSet::new(), canvas: Cell::new(None) }
    }
}

impl RectMask2D {
    /// A mask as serialized: `m_Padding`, `m_Softness`.
    pub fn new(padding: Vec4, softness: [i32; 2]) -> Self {
        Self { padding, softness, ..Self::default() }
    }
}

/// A MaskableGraphic's clipping half, with what its CanvasRenderer was last told.
#[derive(Clone, Debug)]
pub struct Clippable {
    pub enabled: bool,
    pub maskable: bool,
    pub parent_mask: Option<NodeId>,
    /// `CanvasRenderer.EnableRectClipping` / `DisableRectClipping`
    pub clip_rect: Option<Rect>,
    pub clip_softness: Vec2,
    pub cull: bool,
    /// Calls that set `clip_rect`, and the times `cull` changed (`onCullStateChanged`).
    pub clip_calls: u32,
    pub culls: u32,
}

impl Default for Clippable {
    fn default() -> Self {
        Self { enabled: true, maskable: true, parent_mask: None, clip_rect: None, clip_softness: [0.0; 2], cull: false, clip_calls: 0, culls: 0 }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ClipCanvas {
    /// `renderMode` is ScreenSpaceOverlay or ScreenSpaceCamera
    pub screen_space: bool,
    pub override_sorting: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ClipGroup {
    pub enabled: bool,
    pub alpha: f32,
    pub ignore_parent_groups: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Clipping {
    pub masks: BTreeMap<NodeId, RectMask2D>,
    pub graphics: BTreeMap<NodeId, Clippable>,
    pub canvases: BTreeMap<NodeId, ClipCanvas>,
    pub groups: BTreeMap<NodeId, ClipGroup>,
    /// Graphics whose cull changed since the tree last looked (`Graphic.OnCullingChanged`).
    pub(crate) cull_changed: Vec<NodeId>,
}

/// port: MaskUtilities.IsDescendantOrSelf
fn is_descendant_or_self(ui: &Ui, father: NodeId, child: NodeId) -> bool {
    parents(ui, child).any(|n| n == father)
}

impl Clipping {
    /// port: RectMask2D.Canvas — the outermost Canvas on the active objects above, kept once found.
    pub fn mask_canvas(&self, ui: &Ui, mask: NodeId) -> Option<NodeId> {
        let cache = &self.masks[&mask].canvas;
        if cache.get().is_none() {
            cache.set(parents(ui, mask).filter(|&n| ui.active_in_hierarchy(n) && self.canvases.contains_key(&n)).last());
        }
        cache.get()
    }

    /// `Canvas.rootCanvas`: the outermost Canvas above, whatever its state.
    pub fn root_canvas(&self, ui: &Ui, node: NodeId) -> Option<NodeId> {
        parents(ui, node).filter(|n| self.canvases.contains_key(n)).last()
    }

    /// `canvasRenderer.cull` of the node's graphic.
    pub fn is_culled(&self, graphic: NodeId) -> bool {
        self.graphics.get(&graphic).is_some_and(|g| g.cull)
    }

    /// port: RectMask2D.OnTransformParentChanged
    pub(crate) fn mask_hierarchy_changed(&mut self, mask: NodeId) {
        let m = self.masks.get_mut(&mask).unwrap();
        m.canvas.set(None);
        m.should_recalculate_clip_rects = true;
    }

    fn mask_active(&self, mask: NodeId) -> bool {
        self.masks[&mask].enabled
    }

    /// The loop both MaskUtilities lookups share: no Canvas above `from` that sorts on its own may stand between it and the mask.
    fn sorts_with(&self, ui: &Ui, from: NodeId, mask: NodeId) -> bool {
        let canvases: Vec<NodeId> = parents(ui, from).filter(|n| self.canvases.contains_key(n)).collect();
        !canvases.iter().rev().any(|&c| !is_descendant_or_self(ui, c, mask) && self.canvases[&c].override_sorting)
    }

    /// port: MaskUtilities.GetRectMaskForClippable
    pub fn rect_mask_for_clippable(&self, ui: &Ui, clippable: NodeId) -> Option<NodeId> {
        for mask in parents(ui, clippable).filter(|n| self.masks.contains_key(n)) {
            if mask == clippable || !self.mask_active(mask) {
                continue;
            }
            return self.sorts_with(ui, clippable, mask).then_some(mask);
        }
        None
    }

    /// port: MaskUtilities.GetRectMasksForClip
    pub fn rect_masks_for_clip(&self, ui: &Ui, clipper: NodeId) -> Vec<NodeId> {
        let above: Vec<NodeId> = parents(ui, clipper).filter(|n| self.masks.contains_key(n)).collect();
        above.into_iter().rev().filter(|&mask| self.mask_active(mask) && self.sorts_with(ui, clipper, mask)).collect()
    }

    /// port: MaskUtilities.Notify2DMaskStateChanged — `GetComponentsInChildren` skips inactive objects.
    fn notify_2d_mask_state_changed(&mut self, ui: &Ui, mask: NodeId) {
        let below: Vec<NodeId> = self.graphics.keys().copied().filter(|&g| g != mask && ui.active_in_hierarchy(g) && is_descendant_or_self(ui, mask, g)).collect();
        for graphic in below {
            self.update_clip_parent(ui, graphic);
        }
    }

    /// port: RectMask2D.OnEnable, RectMask2D.OnDisable
    pub fn set_mask_enabled(&mut self, ui: &Ui, mask: NodeId, value: bool) {
        let m = self.masks.get_mut(&mask).unwrap();
        if m.enabled == value {
            return;
        }
        m.enabled = value;
        if value {
            m.should_recalculate_clip_rects = true;
            m.was_visible_last_frame = true;
        } else {
            m.maskable_targets.clear();
            m.clippers.clear();
        }
        self.notify_2d_mask_state_changed(ui, mask);
    }

    /// `RectMask2D.OnEnable` of a mask built enabled.
    pub fn mask_on_enable(&mut self, ui: &Ui, mask: NodeId) {
        self.masks.get_mut(&mask).unwrap().enabled = false;
        self.set_mask_enabled(ui, mask, true);
    }

    /// port: RectMask2D.padding (set)
    pub fn set_padding(&mut self, ui: &Ui, mask: NodeId, value: Vec4) {
        self.masks.get_mut(&mask).unwrap().padding = value;
        self.notify_2d_mask_state_changed(ui, mask);
    }

    /// port: RectMask2D.softness (set)
    pub fn set_softness(&mut self, ui: &Ui, mask: NodeId, value: [i32; 2]) {
        self.masks.get_mut(&mask).unwrap().softness = value.map(|v| mathf::max_int(0, v));
        self.notify_2d_mask_state_changed(ui, mask);
    }

    /// port: MaskableGraphic.OnEnable, MaskableGraphic.OnDisable (the clipping half)
    pub fn set_graphic_enabled(&mut self, ui: &Ui, graphic: NodeId, value: bool) {
        if self.graphics[&graphic].enabled != value {
            self.graphics.get_mut(&graphic).unwrap().enabled = value;
            self.update_clip_parent(ui, graphic);
        }
    }

    /// port: MaskableGraphic.UpdateClipParent, MaskableGraphic.RecalculateClipping
    pub fn update_clip_parent(&mut self, ui: &Ui, graphic: NodeId) {
        let g = &self.graphics[&graphic];
        let rect_mask_2d = if g.maskable && g.enabled { self.rect_mask_for_clippable(ui, graphic) } else { None };
        if let Some(parent_mask) = g.parent_mask
            && (rect_mask_2d != Some(parent_mask) || !self.mask_active(parent_mask))
        {
            self.remove_clippable(parent_mask, graphic);
            self.update_cull(graphic, false);
        }
        if let Some(mask) = rect_mask_2d
            && self.mask_active(mask)
        {
            self.add_clippable(mask, graphic);
        }
        self.graphics.get_mut(&graphic).unwrap().parent_mask = rect_mask_2d;
    }

    /// port: RectMask2D.AddClippable
    fn add_clippable(&mut self, mask: NodeId, clippable: NodeId) {
        let m = self.masks.get_mut(&mask).unwrap();
        m.should_recalculate_clip_rects = true;
        m.maskable_targets.insert(clippable);
        m.force_clip = true;
    }

    /// port: RectMask2D.RemoveClippable
    fn remove_clippable(&mut self, mask: NodeId, clippable: NodeId) {
        self.masks.get_mut(&mask).unwrap().should_recalculate_clip_rects = true;
        self.set_clip_rect(clippable, Rect::default(), false);
        let m = self.masks.get_mut(&mask).unwrap();
        m.maskable_targets.remove(&clippable);
        m.force_clip = true;
    }

    /// port: MaskableGraphic.SetClipRect
    pub(crate) fn set_clip_rect(&mut self, graphic: NodeId, clip_rect: Rect, valid_rect: bool) {
        let g = self.graphics.get_mut(&graphic).unwrap();
        g.clip_rect = valid_rect.then_some(clip_rect);
        g.clip_calls += 1;
    }

    /// port: MaskableGraphic.Cull
    pub(crate) fn cull(&mut self, ui: &Ui, graphic: NodeId, clip_rect: Rect, valid_rect: bool) {
        let root_canvas = ui.graphic_on(graphic).and_then(|c| ui.graphic_canvas(c)).and_then(|canvas| self.root_canvas(ui, canvas));
        let cull = !valid_rect || !overlaps(clip_rect, graphic_root_canvas_rect(ui, graphic, root_canvas), true);
        self.update_cull(graphic, cull);
    }

    /// port: MaskableGraphic.UpdateCull
    fn update_cull(&mut self, graphic: NodeId, cull: bool) {
        let g = self.graphics.get_mut(&graphic).unwrap();
        if g.cull != cull {
            g.cull = cull;
            g.culls += 1;
            self.cull_changed.push(graphic);
        }
    }

    /// port: RectMask2D.UpdateClipSoftness
    pub fn update_clip_softness(&mut self, ui: &Ui, mask: NodeId) {
        if self.mask_canvas(ui, mask).is_none() {
            return;
        }
        let m = &self.masks[&mask];
        let softness = m.softness.map(|v| v as f32);
        for target in m.maskable_targets.clone() {
            self.graphics.get_mut(&target).unwrap().clip_softness = softness;
        }
    }
}
