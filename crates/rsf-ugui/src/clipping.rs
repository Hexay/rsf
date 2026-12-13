//! RectMask2D clipping: which mask clips a graphic, the clip rect a chain of masks leaves, and what each
//! graphic's renderer is told (clip rect, softness, cull). State lives in a side table keyed by node, one
//! mask and one graphic a node at most; every object is taken as active and every Canvas as enabled.
//! Geometry and the native model it reads: `clip_rects.rs`.

use std::collections::{BTreeMap, BTreeSet};

use rsf_unity::mathf;

use crate::clip_rects::{canvas_rect, find_cull_and_clip_world_rect, graphic_root_canvas_rect, mask_root_canvas_rect, overlaps, parents};
use crate::tree::{NodeId, Rect, Ui, Vec2};
use crate::vertex_helper::Vec4;

#[derive(Clone, Debug)]
pub struct RectMask2D {
    pub enabled: bool,
    pub padding: Vec4,
    pub softness: [i32; 2],
    pub clippers: Vec<NodeId>,
    pub last_clip_rect_canvas_space: Rect,
    should_recalculate_clip_rects: bool,
    force_clip: bool,
    was_visible_last_frame: bool,
    maskable_targets: BTreeSet<NodeId>,
}

impl Default for RectMask2D {
    fn default() -> Self {
        Self { enabled: true, padding: [0.0; 4], softness: [0; 2], clippers: Vec::new(), last_clip_rect_canvas_space: Rect::default(), should_recalculate_clip_rects: false, force_clip: false, was_visible_last_frame: true, maskable_targets: BTreeSet::new() }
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
    /// Calls that set `clip_rect`, and `Cull` calls that came out culled: what an oracle whose renderer keeps no cull can see.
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
}

/// port: MaskUtilities.IsDescendantOrSelf
fn is_descendant_or_self(ui: &Ui, father: NodeId, child: NodeId) -> bool {
    parents(ui, child).any(|n| n == father)
}

impl Clipping {
    /// port: RectMask2D.Canvas (the outermost Canvas above; it is also that Canvas's `rootCanvas`)
    pub fn mask_canvas(&self, ui: &Ui, node: NodeId) -> Option<NodeId> {
        parents(ui, node).filter(|n| self.canvases.contains_key(n)).last()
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

    /// port: MaskUtilities.Notify2DMaskStateChanged
    fn notify_2d_mask_state_changed(&mut self, ui: &Ui, mask: NodeId) {
        let below: Vec<NodeId> = self.graphics.keys().copied().filter(|&g| g != mask && is_descendant_or_self(ui, mask, g)).collect();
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
    fn set_clip_rect(&mut self, graphic: NodeId, clip_rect: Rect, valid_rect: bool) {
        let g = self.graphics.get_mut(&graphic).unwrap();
        g.clip_rect = valid_rect.then_some(clip_rect);
        g.clip_calls += 1;
    }

    /// port: MaskableGraphic.Cull
    fn cull(&mut self, ui: &Ui, graphic: NodeId, clip_rect: Rect, valid_rect: bool) {
        let cull = !valid_rect || !overlaps(clip_rect, graphic_root_canvas_rect(ui, graphic, self.mask_canvas(ui, graphic)), true);
        self.graphics.get_mut(&graphic).unwrap().culls += u32::from(cull);
        self.update_cull(graphic, cull);
    }

    /// port: MaskableGraphic.UpdateCull
    fn update_cull(&mut self, graphic: NodeId, cull: bool) {
        self.graphics.get_mut(&graphic).unwrap().cull = cull;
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

    /// port: RectMask2D.GetInheritedAlpha
    fn inherited_alpha(&self, ui: &Ui, mask: NodeId) -> f32 {
        let mut num = 1.0;
        for group in parents(ui, mask).filter_map(|n| self.groups.get(&n)) {
            if group.enabled {
                num *= group.alpha;
                if group.ignore_parent_groups {
                    break;
                }
            }
        }
        num
    }

    /// port: RectMask2D.PerformClipping
    pub fn perform_clipping(&mut self, ui: &Ui, mask: NodeId, has_moved: bool) {
        let Some(canvas) = self.mask_canvas(ui, mask) else { return };
        if self.inherited_alpha(ui, mask) <= 0.0 {
            self.masks.get_mut(&mask).unwrap().was_visible_last_frame = false;
            return;
        }
        let num = !self.masks[&mask].was_visible_last_frame;
        self.masks.get_mut(&mask).unwrap().was_visible_last_frame = true;
        if self.masks[&mask].should_recalculate_clip_rects {
            let clippers = self.rect_masks_for_clip(ui, mask);
            let m = self.masks.get_mut(&mask).unwrap();
            m.clippers = clippers;
            m.should_recalculate_clip_rects = false;
        }
        let parents: Vec<(Rect, Vec4)> = self.masks[&mask].clippers.iter().map(|&c| (canvas_rect(ui, c, self.mask_canvas(ui, c)), self.masks[&c].padding)).collect();
        let (mut rect, mut valid_rect) = find_cull_and_clip_world_rect(&parents);
        if self.canvases[&canvas].screen_space && !overlaps(rect, mask_root_canvas_rect(ui, mask, Some(canvas)), true) {
            rect = Rect::default();
            valid_rect = false;
        }
        let m = &self.masks[&mask];
        let targets = m.maskable_targets.clone();
        let (sets, culls_all) = if num || !(rect == m.last_clip_rect_canvas_space) { (true, true) } else { (m.force_clip, false) };
        for target in targets {
            if sets {
                self.set_clip_rect(target, rect, valid_rect);
            }
            if culls_all || has_moved {
                self.cull(ui, target, rect, valid_rect);
            }
        }
        let m = self.masks.get_mut(&mask).unwrap();
        m.last_clip_rect_canvas_space = rect;
        m.force_clip = false;
    }

    /// port: ClipperRegistry.Cull
    pub fn cull_all(&mut self, ui: &Ui, has_moved: bool) {
        let enabled: Vec<NodeId> = self.masks.iter().filter(|(_, m)| m.enabled).map(|(&n, _)| n).collect();
        for mask in enabled {
            self.perform_clipping(ui, mask, has_moved);
        }
    }
}
