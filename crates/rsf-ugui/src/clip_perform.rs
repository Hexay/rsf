//! One clipping pass: `RectMask2D.PerformClipping` for every enabled mask, as `ClipperRegistry.Cull` runs it.

use crate::clip_rects::{canvas_rect, find_cull_and_clip_world_rect, mask_root_canvas_rect, overlaps, parents};
use crate::clipping::Clipping;
use crate::tree::{NodeId, Rect, Ui};
use crate::vertex_helper::Vec4;

impl Clipping {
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
        let root_canvas = self.root_canvas(ui, canvas).unwrap_or(canvas);
        if self.canvases[&root_canvas].screen_space && !overlaps(rect, mask_root_canvas_rect(ui, mask, Some(root_canvas)), true) {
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
