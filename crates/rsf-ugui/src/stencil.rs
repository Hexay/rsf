//! Stencil masking: Mask, a MaskableGraphic's stencil depth, and StencilMaterial as the properties of the
//! material it returns. A custom material is a function of those properties: StencilMaterial's list and its
//! reference counts only decide when one is destroyed, which nothing here can see. The base material always
//! has the stencil properties; no Canvas overrides sorting (UI-PORT.md § Native model).
//! TODO: Mask.IsRaycastLocationValid, the warning past eight nested masks, a Text as the mask's graphic.

use crate::clip_rects::parents;
use crate::tree::{CompId, Kind, NodeId, Ui};

/// `StencilOp`, `CompareFunction` and `ColorWriteMask` values.
const KEEP: i32 = 0;
const ZERO: i32 = 1;
const REPLACE: i32 = 2;
const EQUAL: i32 = 3;
const ALWAYS: i32 = 8;
const ALL: i32 = 15;

/// What `StencilMaterial.Add` set on its copy of the base material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StencilMaterial {
    pub stencil_id: i32,
    pub operation: i32,
    pub compare_function: i32,
    pub read_mask: i32,
    pub write_mask: i32,
    pub color_mask: i32,
}

impl StencilMaterial {
    /// `_UseUIAlphaClip` and the UNITY_UI_ALPHACLIP keyword.
    pub fn use_alpha_clip(&self) -> bool {
        self.operation != KEEP && self.write_mask > 0
    }
}

/// A material a renderer is handed: the graphic's own, or a stencil copy of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Material {
    #[default]
    Base,
    Stencil(StencilMaterial),
}

/// port: StencilMaterial.Add(Material,int,StencilOp,CompareFunction,ColorWriteMask,int,int)
fn add(base_mat: Material, stencil_id: i32, operation: i32, compare_function: i32, color_mask: i32, read_mask: i32, write_mask: i32) -> Material {
    if stencil_id <= 0 && color_mask == ALL {
        return base_mat;
    }
    Material::Stencil(StencilMaterial { stencil_id, operation, compare_function, read_mask, write_mask, color_mask })
}

/// MaskableGraphic's stencil fields.
#[derive(Clone, Copy, Debug)]
pub struct Masking {
    pub(crate) should_recalculate_stencil: bool,
    /// `m_StencilValue`: the masks above, as of the last material rebuild.
    pub stencil_value: i32,
    pub(crate) is_masking_graphic: bool,
}

impl Default for Masking {
    fn default() -> Self {
        Self { should_recalculate_stencil: true, stencil_value: 0, is_masking_graphic: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mask {
    pub show_mask_graphic: bool,
}

impl Default for Mask {
    fn default() -> Self {
        Self { show_mask_graphic: true }
    }
}

impl Ui {
    fn mask_mut(&mut self, c: CompId) -> &mut Mask {
        match &mut self.comp_mut(c).kind {
            Kind::Mask(mask) => mask,
            _ => panic!("not a Mask"),
        }
    }

    /// port: Mask.MaskEnabled
    fn mask_enabled(&self, c: CompId) -> bool {
        self.is_active_and_enabled(c) && self.graphic_on(c.node).is_some()
    }

    /// port: Mask.set_showMaskGraphic
    pub fn mask_set_show_mask_graphic(&mut self, c: CompId, value: bool) {
        if self.mask_mut(c).show_mask_graphic != value {
            self.mask_mut(c).show_mask_graphic = value;
            if let Some(graphic) = self.graphic_on(c.node) {
                self.graphic_set_material_dirty(graphic);
            }
        }
    }

    /// port: Mask.OnEnable
    pub(crate) fn mask_on_enable(&mut self, c: CompId) {
        if let Some(graphic) = self.graphic_on(c.node) {
            self.graphic_mut(graphic).rendered.has_pop_instruction = true;
            self.graphic_set_material_dirty(graphic);
            self.graphic_mut(graphic).masking.is_masking_graphic = true;
        }
        self.notify_stencil_state_changed(c.node);
    }

    /// port: Mask.OnDisable
    pub(crate) fn mask_on_disable(&mut self, c: CompId) {
        if let Some(graphic) = self.graphic_on(c.node) {
            self.graphic_set_material_dirty(graphic);
            let g = self.graphic_mut(graphic);
            (g.rendered.has_pop_instruction, g.rendered.pop_material_count) = (false, 0);
            g.masking.is_masking_graphic = false;
        }
        self.notify_stencil_state_changed(c.node);
    }

    /// port: MaskUtilities.NotifyStencilStateChanged
    pub(crate) fn notify_stencil_state_changed(&mut self, mask: NodeId) {
        let below = |ui: &Ui, n: NodeId| n != mask && ui.active_in_hierarchy(n) && parents(ui, n).any(|p| p == mask);
        let maskables: Vec<CompId> = (0..self.nodes.len()).filter(|&n| below(self, n)).filter_map(|n| self.graphic_on(n)).collect();
        for maskable in maskables {
            self.graphic_recalculate_masking(maskable);
        }
    }

    /// port: MaskableGraphic.RecalculateMasking
    fn graphic_recalculate_masking(&mut self, c: CompId) {
        self.graphic_mut(c).masking.should_recalculate_stencil = true;
        self.graphic_set_material_dirty(c);
    }

    /// port: MaskUtilities.FindRootSortOverrideCanvas
    fn find_root_sort_override_canvas(&self, start: NodeId) -> Option<NodeId> {
        parents(self, start).filter(|&n| self.active_in_hierarchy(n) && self.clip.canvases.contains_key(&n)).last()
    }

    /// port: MaskUtilities.GetStencilDepth
    fn stencil_depth(&self, transform: NodeId, stop_after: Option<NodeId>) -> i32 {
        let mut num = 0;
        if Some(transform) == stop_after {
            return num;
        }
        let mut parent = self.nodes[transform].parent;
        while let Some(p) = parent {
            let masks = self.components_where(p, |k| matches!(k, Kind::Mask(_)));
            if masks.iter().any(|&mask| self.mask_enabled(mask) && self.graphic_on(p).is_some_and(|graphic| self.is_active_and_enabled(graphic))) {
                num += 1;
            }
            if Some(p) == stop_after {
                break;
            }
            parent = self.nodes[p].parent;
        }
        num
    }

    /// port: Mask.GetModifiedMaterial
    fn mask_get_modified_material(&mut self, c: CompId, base_material: Material) -> Material {
        if !self.mask_enabled(c) {
            return base_material;
        }
        let stop_after = self.find_root_sort_override_canvas(c.node);
        let stencil_depth = self.stencil_depth(c.node, stop_after);
        if stencil_depth >= 8 {
            return base_material;
        }
        let Kind::Mask(mask) = self.comp(c).kind else { panic!("not a Mask") };
        let color_mask = if mask.show_mask_graphic { ALL } else { 0 };
        let Some(graphic) = self.graphic_on(c.node) else { return base_material };
        let rendered = &mut self.graphic_mut(graphic).rendered;
        let num = 1 << stencil_depth;
        let (mask_material, unmask_material) = if num == 1 {
            (add(base_material, 1, REPLACE, ALWAYS, color_mask, 255, 255), add(base_material, 1, ZERO, ALWAYS, 0, 255, 255))
        } else {
            rendered.has_pop_instruction = true;
            (add(base_material, num | (num - 1), REPLACE, EQUAL, color_mask, num - 1, num | (num - 1)), add(base_material, num - 1, REPLACE, EQUAL, 0, num - 1, num | (num - 1)))
        };
        rendered.pop_material_count = 1;
        rendered.pop_material = Some(unmask_material);
        mask_material
    }

    /// port: MaskableGraphic.GetModifiedMaterial
    fn graphic_get_modified_material(&mut self, c: CompId, base_material: Material) -> Material {
        if self.graphic(c).masking.should_recalculate_stencil {
            let stencil_value = if self.graphic(c).maskable { self.stencil_depth(c.node, self.find_root_sort_override_canvas(c.node)) } else { 0 };
            let masking = &mut self.graphic_mut(c).masking;
            (masking.stencil_value, masking.should_recalculate_stencil) = (stencil_value, false);
        }
        let masking = self.graphic(c).masking;
        if masking.stencil_value > 0 && !masking.is_masking_graphic {
            let bits = (1 << masking.stencil_value) - 1;
            return add(base_material, bits, KEEP, EQUAL, ALL, bits, 0);
        }
        base_material
    }

    /// port: Graphic.get_materialForRendering — the node's IMaterialModifiers in component order.
    pub(crate) fn graphic_material_for_rendering(&mut self, c: CompId) -> Material {
        let mut modified_material = Material::Base;
        for index in 0..self.nodes[c.node].components.len() {
            let modifier = CompId { node: c.node, index };
            modified_material = match self.comp(modifier).kind {
                Kind::Graphic(_) => self.graphic_get_modified_material(modifier, modified_material),
                Kind::Mask(_) => self.mask_get_modified_material(modifier, modified_material),
                _ => modified_material,
            };
        }
        modified_material
    }
}
