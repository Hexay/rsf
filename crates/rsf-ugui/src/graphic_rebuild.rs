//! Graphic's dirty flags and its side of the canvas update: who marks what, the graphic rebuild queue of
//! CanvasUpdateRegistry and the PreRender rebuild that hands the renderer a mesh and a texture.
//! The queue is a set here: its order decides nothing a graphic can see of another.
//! The material a rebuild hands over: stencil.rs.
//! TODO: GraphicRegistry (raycast lists), OnCanvasHierarchyChanged (nothing native sends it).

use crate::effects::{MeshEffect, MeshSource, do_mesh_generation};
use crate::graphic::GraphicSource;
use crate::image::GraphicGeometry;
use crate::sprite::Texture;
use crate::tree::{CompId, Kind, NodeId, Ui};
use crate::vertex_helper::VertexHelper;

impl Ui {
    /// port: Graphic.CacheCanvas
    fn graphic_cache_canvas(&self, c: CompId) {
        let mut found = None;
        let mut parent = Some(c.node);
        while let Some(n) = parent {
            if let Some(&canvas) = self.components_where(n, |k| matches!(k, Kind::Canvas(_))).first()
                && self.is_active_and_enabled(canvas)
            {
                found = Some(n);
                break;
            }
            parent = self.nodes[n].parent;
        }
        self.graphic(c).canvas.set(found);
    }

    /// port: Graphic.get_canvas
    pub fn graphic_canvas(&self, c: CompId) -> Option<NodeId> {
        if self.graphic(c).canvas.get().is_none() {
            self.graphic_cache_canvas(c);
        }
        self.graphic(c).canvas.get()
    }

    /// `canvas.referencePixelsPerUnit`, when the graphic has a canvas.
    pub fn graphic_reference_pixels_per_unit(&self, c: CompId) -> Option<f32> {
        let canvas = self.graphic_canvas(c)?;
        self.nodes[canvas].components.iter().find_map(|component| match &component.kind {
            Kind::Canvas(canvas) => Some(canvas.reference_pixels_per_unit),
            _ => None,
        })
    }

    /// port: Graphic.SetAllDirty
    pub(crate) fn graphic_set_all_dirty(&mut self, c: CompId) {
        let g = self.graphic_mut(c);
        let (skip_layout, skip_material) = (g.skip_layout_update, g.skip_material_update);
        (g.skip_layout_update, g.skip_material_update) = (false, false);
        if !skip_layout {
            self.graphic_set_layout_dirty(c);
        }
        if !skip_material {
            self.graphic_set_material_dirty(c);
        }
        self.graphic_set_vertices_dirty(c);
    }

    /// port: Graphic.SetLayoutDirty
    pub(crate) fn graphic_set_layout_dirty(&mut self, c: CompId) {
        if self.is_active_and_enabled(c) {
            self.mark_layout_for_rebuild(c.node);
        }
    }

    /// port: Graphic.SetVerticesDirty
    pub fn graphic_set_vertices_dirty(&mut self, c: CompId) {
        if self.is_active_and_enabled(c) {
            self.graphic_mut(c).verts_dirty = true;
            self.register_canvas_element_for_graphic_rebuild(c);
        }
    }

    /// port: Graphic.SetMaterialDirty
    pub fn graphic_set_material_dirty(&mut self, c: CompId) {
        if self.is_active_and_enabled(c) {
            self.graphic_mut(c).material_dirty = true;
            self.register_canvas_element_for_graphic_rebuild(c);
        }
    }

    /// port: CanvasUpdateRegistry.InternalRegisterCanvasElementForGraphicRebuild
    fn register_canvas_element_for_graphic_rebuild(&mut self, c: CompId) {
        if self.performing_graphic_update {
            self.logged_exceptions += 1;
            return;
        }
        if !self.graphic_rebuild_queue.contains(&c) {
            self.graphic_rebuild_queue.push(c);
        }
    }

    /// port: CanvasUpdateRegistry.DisableCanvasElementForRebuild
    /// port: CanvasUpdateRegistry.InternalDisableCanvasElementForLayoutRebuild — a graphic is never in that queue.
    /// port: CanvasUpdateRegistry.InternalDisableCanvasElementForGraphicRebuild
    fn disable_canvas_element_for_rebuild(&mut self, c: CompId) {
        if self.performing_layout_update {
            self.logged_exceptions += 1;
        }
        if self.performing_graphic_update {
            self.logged_exceptions += 1;
            return;
        }
        self.graphic_rebuild_queue.retain(|&queued| queued != c);
    }

    /// port: Graphic.OnEnable
    /// port: MaskableGraphic.OnEnable
    pub(crate) fn graphic_on_enable(&mut self, c: CompId) {
        self.graphic_mut(c).masking.should_recalculate_stencil = true;
        self.graphic_cache_canvas(c);
        self.graphic_set_all_dirty(c);
        self.graphic_update_clip_parent(c);
        self.graphic_set_material_dirty(c);
        self.graphic_notify_if_masking(c);
    }

    /// port: Graphic.OnDisable
    /// port: MaskableGraphic.OnDisable
    pub(crate) fn graphic_on_disable(&mut self, c: CompId) {
        self.graphic_mut(c).masking.should_recalculate_stencil = true;
        self.disable_canvas_element_for_rebuild(c);
        let rendered = &mut self.graphic_mut(c).rendered;
        rendered.clears += 1;
        rendered.mesh = None;
        self.mark_layout_for_rebuild(c.node);
        self.graphic_update_clip_parent(c);
        self.graphic_notify_if_masking(c);
    }

    fn graphic_notify_if_masking(&mut self, c: CompId) {
        if self.graphic(c).masking.is_masking_graphic {
            self.notify_stencil_state_changed(c.node);
        }
    }

    /// port: Graphic.OnRectTransformDimensionsChange
    pub(crate) fn graphic_on_rect_transform_dimensions_change(&mut self, c: CompId) {
        if self.active_in_hierarchy(c.node) {
            if self.performing_layout_update {
                self.graphic_set_vertices_dirty(c);
                return;
            }
            self.graphic_set_vertices_dirty(c);
            self.graphic_set_layout_dirty(c);
        }
    }

    /// port: Graphic.OnTransformParentChanged
    /// port: MaskableGraphic.OnTransformParentChanged
    pub(crate) fn graphic_on_transform_parent_changed(&mut self, c: CompId) {
        self.graphic(c).canvas.set(None);
        if self.is_active_and_enabled(c) {
            self.graphic_mut(c).masking.should_recalculate_stencil = true;
            self.graphic_cache_canvas(c);
            self.graphic_set_all_dirty(c);
            self.graphic_update_clip_parent(c);
            self.graphic_set_material_dirty(c);
        }
    }

    /// port: Graphic.OnCullingChanged
    pub(crate) fn graphic_on_culling_changed(&mut self, c: CompId) {
        let g = self.graphic(c);
        if !self.clip.is_culled(c.node) && (g.verts_dirty || g.material_dirty) {
            self.register_canvas_element_for_graphic_rebuild(c);
        }
    }

    /// port: BaseMeshEffect.OnEnable
    /// port: BaseMeshEffect.OnDisable
    pub(crate) fn mesh_effect_set_graphic_dirty(&mut self, c: CompId) {
        if let Some(graphic) = self.graphic_on(c.node) {
            self.graphic_set_vertices_dirty(graphic);
        }
    }

    /// The graphic half of `CanvasUpdateRegistry.PerformUpdate`: PreRender for every queued graphic; LatePreRender does nothing.
    pub(crate) fn perform_graphic_update(&mut self) {
        self.performing_graphic_update = true;
        for c in std::mem::take(&mut self.graphic_rebuild_queue) {
            self.graphic_rebuild(c);
        }
        self.performing_graphic_update = false;
    }

    /// port: Graphic.Rebuild
    fn graphic_rebuild(&mut self, c: CompId) {
        if self.clip.is_culled(c.node) {
            return;
        }
        if self.graphic(c).verts_dirty {
            self.graphic_update_geometry(c);
            self.graphic_mut(c).verts_dirty = false;
        }
        if self.graphic(c).material_dirty {
            self.graphic_update_material(c);
            self.graphic_mut(c).material_dirty = false;
        }
    }

    /// What a graphic's mesh reads of its object; `pixelPerfect` is false in the native model, so no rect is pixel adjusted.
    pub fn graphic_geometry(&self, c: CompId) -> GraphicGeometry {
        let rect = self.rect(c.node);
        GraphicGeometry { rect, pixel_adjusted_rect: rect, pivot: self.nodes[c.node].rt.pivot, color: self.graphic(c).color, canvas_reference_pixels_per_unit: self.graphic_reference_pixels_per_unit(c) }
    }

    /// port: Graphic.UpdateGeometry — the mesh the renderer gets.
    fn graphic_update_geometry(&mut self, c: CompId) {
        let g = self.graphic_geometry(c);
        let effects: Vec<(MeshEffect, bool)> = (0..self.nodes[c.node].components.len())
            .filter_map(|index| match &self.nodes[c.node].components[index].kind {
                Kind::MeshEffect(MeshEffect::GraphicTransform(_)) => Some((MeshEffect::Matrix(self.graphic_transformation_matrix(c.node)?), true)),
                Kind::MeshEffect(effect) => Some((effect.clone(), self.is_active_and_enabled(CompId { node: c.node, index }))),
                _ => None,
            })
            .collect();
        let modifiers: Vec<(&MeshEffect, bool)> = effects.iter().map(|(effect, active)| (effect, *active)).collect();
        let mut vh = VertexHelper::default();
        let logged = match &mut self.graphic_mut(c).source {
            GraphicSource::Image(image) => do_mesh_generation(MeshSource::Image(image), &g, &modifiers, &mut vh),
            GraphicSource::RawImage(raw) => do_mesh_generation(MeshSource::RawImage(raw), &g, &modifiers, &mut vh),
        };
        self.logged_exceptions += u32::from(logged);
        let rendered = &mut self.graphic_mut(c).rendered;
        rendered.mesh = Some(vh);
        rendered.meshes += 1;
    }

    /// port: Image.get_mainTexture — no material carries a texture here; `None` is a sprite without one.
    pub fn graphic_main_texture(&self, c: CompId) -> Option<Texture> {
        match &self.graphic(c).source {
            GraphicSource::Image(image) => image.active_sprite().map_or(Some(Texture::WHITE), |sprite| sprite.texture),
            GraphicSource::RawImage(raw) => Some(raw.main_texture()),
        }
    }

    /// port: Graphic.UpdateMaterial
    /// port: Image.UpdateMaterial — a sprite has no alpha-split and no secondary texture in the native model.
    fn graphic_update_material(&mut self, c: CompId) {
        if self.is_active_and_enabled(c) {
            let material = self.graphic_material_for_rendering(c);
            let texture = self.graphic_main_texture(c);
            let rendered = &mut self.graphic_mut(c).rendered;
            rendered.materials += 1;
            rendered.material = Some(material);
            rendered.texture = texture;
        }
    }
}
