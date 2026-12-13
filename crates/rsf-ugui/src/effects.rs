//! The mesh effects (Shadow, Outline, PositionAsUV1), RawImage's quad, and the generation pass that runs a
//! graphic's populate step and then its modifiers.

use crate::graphic::Color;
use crate::image::{GraphicGeometry, Image, graphic_populate_mesh};
use crate::sprite::Texture;
use crate::tree::{Rect, Vec2};
use crate::vertex_helper::{Color32, UiVertex, VertexHelper, color32};

#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    pub effect_color: Color,
    pub effect_distance: Vec2,
    pub use_graphic_alpha: bool,
}

impl Default for Shadow {
    fn default() -> Self {
        Self { effect_color: [0.0, 0.0, 0.0, 0.5], effect_distance: [1.0, -1.0], use_graphic_alpha: true }
    }
}

impl Shadow {
    /// port: Shadow.set_effectDistance — `Vector2 ==` is approximate: a write that close is not stored. True when it is.
    pub fn set_effect_distance(&mut self, mut value: Vec2) -> bool {
        for v in &mut value {
            if *v > 600.0 {
                *v = 600.0;
            }
            if *v < -600.0 {
                *v = -600.0;
            }
        }
        let (num, num2) = (self.effect_distance[0] - value[0], self.effect_distance[1] - value[1]);
        let stored = !(num * num + num2 * num2 < 9.999_999_4e-11);
        if stored {
            self.effect_distance = value;
        }
        stored
    }

    /// port: Shadow.ApplyShadowZeroAlloc
    /// port: Shadow.ApplyShadow
    fn apply_shadow(&self, verts: &mut Vec<UiVertex>, color: Color32, start: usize, end: usize, x: f32, y: f32) {
        for i in start..end {
            let mut vertex = verts[i];
            verts.push(vertex);
            vertex.position[0] += x;
            vertex.position[1] += y;
            let mut color2 = color;
            if self.use_graphic_alpha {
                color2[3] = (i32::from(color2[3]) * i32::from(verts[i].color[3]) / 255) as u8;
            }
            vertex.color = color2;
            verts[i] = vertex;
        }
    }

    /// port: Shadow.ModifyMesh
    fn modify_mesh(&self, vh: &mut VertexHelper) {
        let mut list = vh.get_ui_vertex_stream();
        let count = list.len();
        self.apply_shadow(&mut list, color32(self.effect_color), 0, count, self.effect_distance[0], self.effect_distance[1]);
        vh.clear();
        vh.add_ui_vertex_triangle_stream(&list);
    }

    /// port: Outline.ModifyMesh
    fn modify_mesh_outline(&self, vh: &mut VertexHelper) {
        let mut list = vh.get_ui_vertex_stream();
        let color = color32(self.effect_color);
        let [x, y] = self.effect_distance;
        let mut start = 0;
        for (x, y) in [(x, y), (x, -y), (-x, y), (-x, -y)] {
            let count = list.len();
            self.apply_shadow(&mut list, color, start, count, x, y);
            start = count;
        }
        vh.clear();
        vh.add_ui_vertex_triangle_stream(&list);
    }
}

/// An `IMeshModifier` component.
#[derive(Clone, Debug, PartialEq)]
pub enum MeshEffect {
    Shadow(Shadow),
    Outline(Shadow),
    PositionAsUv1,
    /// Facepunch.Flexbox's FlexGraphicTransform, as a component.
    GraphicTransform(crate::graphic_transform::GraphicTransform),
    /// A FlexGraphicTransform's `transformationMatrix`, as `Graphic.UpdateGeometry` hands it over.
    Matrix(crate::graphic_transform::Matrix),
}

impl MeshEffect {
    /// `IMeshModifier.ModifyMesh(VertexHelper)` — `is_active`: the component's `IsActive()`.
    /// port: PositionAsUV1.ModifyMesh — it runs disabled too.
    pub fn modify_mesh(&self, vh: &mut VertexHelper, is_active: bool) {
        match self {
            MeshEffect::Shadow(shadow) if is_active => shadow.modify_mesh(vh),
            MeshEffect::Outline(shadow) if is_active => shadow.modify_mesh_outline(vh),
            MeshEffect::PositionAsUv1 => {
                for i in 0..vh.positions.len() {
                    let mut vertex = vh.populate_ui_vertex(i);
                    vertex.uv1 = [vertex.position[0], vertex.position[1], 0.0, 0.0];
                    vh.set_ui_vertex(vertex, i);
                }
            }
            MeshEffect::Matrix(matrix) => crate::graphic_transform::modify_mesh(matrix, vh),
            _ => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RawImage {
    pub texture: Option<Texture>,
    pub uv_rect: Rect,
}

impl Default for RawImage {
    fn default() -> Self {
        Self { texture: None, uv_rect: Rect { x: 0.0, y: 0.0, width: 1.0, height: 1.0 } }
    }
}

impl RawImage {
    /// port: RawImage.set_uvRect — `Rect ==` compares exactly: an equal rect (a zero of the other sign) is not stored. True when it is.
    pub fn set_uv_rect(&mut self, value: Rect) -> bool {
        let stored = !(self.uv_rect == value);
        if stored {
            self.uv_rect = value;
        }
        stored
    }

    /// port: RawImage.get_mainTexture — no material carries a texture here.
    pub(crate) fn main_texture(&self) -> Texture {
        self.texture.unwrap_or(Texture::WHITE)
    }

    /// port: RawImage.OnPopulateMesh
    pub fn on_populate_mesh(&self, g: &GraphicGeometry, vh: &mut VertexHelper) {
        let texture = self.main_texture();
        vh.clear();
        let r = g.pixel_adjusted_rect;
        let vector = [r.x, r.y, r.x + r.width, r.y + r.height];
        let num = texture.width as f32 * texture.texel_size[0];
        let num2 = texture.height as f32 * texture.texel_size[1];
        let color = color32(g.color);
        let uv = self.uv_rect;
        let (x_max, y_max) = (uv.width + uv.x, uv.height + uv.y);
        vh.add_vert([vector[0], vector[1], 0.0], color, [uv.x * num, uv.y * num2, 0.0, 0.0]);
        vh.add_vert([vector[0], vector[3], 0.0], color, [uv.x * num, y_max * num2, 0.0, 0.0]);
        vh.add_vert([vector[2], vector[3], 0.0], color, [x_max * num, y_max * num2, 0.0, 0.0]);
        vh.add_vert([vector[2], vector[1], 0.0], color, [x_max * num, uv.y * num2, 0.0, 0.0]);
        vh.add_triangle(0, 1, 2);
        vh.add_triangle(2, 3, 0);
    }
}

/// What a graphic's `OnPopulateMesh` is.
pub enum MeshSource<'a> {
    Graphic,
    Image(&'a mut Image),
    RawImage(&'a RawImage),
}

/// port: Graphic.DoMeshGeneration — up to `FillMesh`. `modifiers`: the object's IMeshModifier components in
/// order, each with its `IsActive()`. True when Unity logs an error (Image's tile limit).
pub fn do_mesh_generation(source: MeshSource, g: &GraphicGeometry, modifiers: &[(&MeshEffect, bool)], vh: &mut VertexHelper) -> bool {
    let mut logged = false;
    if g.rect.width >= 0.0 && g.rect.height >= 0.0 {
        match source {
            MeshSource::Graphic => graphic_populate_mesh(g, vh),
            MeshSource::Image(image) => logged = image.on_populate_mesh(g, vh),
            MeshSource::RawImage(raw) => raw.on_populate_mesh(g, vh),
        }
    } else {
        vh.clear();
    }
    for (effect, is_active) in modifiers {
        effect.modify_mesh(vh, *is_active);
    }
    logged
}
