//! Image: its properties, the layout values it reports and the simple / sliced mesh. Tiled and filled:
//! image_tiled.rs, image_fill.rs. Setters store only.
//! TODO: SetVerticesDirty / SetLayoutDirty from the setters, `sprite` / `overrideSprite` setters, the sprite-mesh path (`useSpriteMesh`).

use std::cell::Cell;

use rsf_unity::mathf;

use crate::graphic::Color;
use crate::sprite::Sprite;
use crate::tree::{Rect, Vec2};
use crate::vertex_helper::{Color32, Vec3, Vec4, VertexHelper, color32};

/// `Image.Type`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageType {
    #[default]
    Simple,
    Sliced,
    Tiled,
    Filled,
}

/// `Image.FillMethod`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FillMethod {
    Horizontal,
    Vertical,
    Radial90,
    Radial180,
    #[default]
    Radial360,
}

/// What a graphic's mesh reads of its object: `rectTransform.rect`, `GetPixelAdjustedRect()`, the pivot,
/// `color`, and `canvas.referencePixelsPerUnit` when it has a canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphicGeometry {
    pub rect: Rect,
    pub pixel_adjusted_rect: Rect,
    pub pivot: Vec2,
    pub color: Color,
    pub canvas_reference_pixels_per_unit: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub sprite: Option<Sprite>,
    pub override_sprite: Option<Sprite>,
    pub image_type: ImageType,
    pub preserve_aspect: bool,
    pub fill_center: bool,
    pub fill_method: FillMethod,
    pub fill_amount: f32,
    pub fill_clockwise: bool,
    pub fill_origin: i32,
    pub pixels_per_unit_multiplier: f32,
    /// A Cell: the `pixelsPerUnit` getter writes it.
    cached_reference_pixels_per_unit: Cell<f32>,
}

impl Default for Image {
    fn default() -> Self {
        Self {
            sprite: None,
            override_sprite: None,
            image_type: ImageType::default(),
            preserve_aspect: false,
            fill_center: true,
            fill_method: FillMethod::default(),
            fill_amount: 1.0,
            fill_clockwise: true,
            fill_origin: 0,
            pixels_per_unit_multiplier: 1.0,
            cached_reference_pixels_per_unit: Cell::new(100.0),
        }
    }
}

/// port: Image.AddQuad(VertexHelper,Vector2,Vector2,Color32,Vector2,Vector2)
pub(crate) fn add_quad(vh: &mut VertexHelper, pos_min: Vec2, pos_max: Vec2, color: Color32, uv_min: Vec2, uv_max: Vec2) {
    let current_vert_count = vh.current_vert_count();
    vh.add_vert([pos_min[0], pos_min[1], 0.0], color, [uv_min[0], uv_min[1], 0.0, 0.0]);
    vh.add_vert([pos_min[0], pos_max[1], 0.0], color, [uv_min[0], uv_max[1], 0.0, 0.0]);
    vh.add_vert([pos_max[0], pos_max[1], 0.0], color, [uv_max[0], uv_max[1], 0.0, 0.0]);
    vh.add_vert([pos_max[0], pos_min[1], 0.0], color, [uv_max[0], uv_min[1], 0.0, 0.0]);
    vh.add_triangle(current_vert_count, current_vert_count + 1, current_vert_count + 2);
    vh.add_triangle(current_vert_count + 2, current_vert_count + 3, current_vert_count);
}

/// port: Image.AddQuad(VertexHelper,Vector3[],Color32,Vector3[])
pub(crate) fn add_quad_corners(vh: &mut VertexHelper, quad_positions: &[Vec3; 4], color: Color32, quad_uvs: &[Vec3; 4]) {
    let current_vert_count = vh.current_vert_count();
    for i in 0..4 {
        vh.add_vert(quad_positions[i], color, [quad_uvs[i][0], quad_uvs[i][1], quad_uvs[i][2], 0.0]);
    }
    vh.add_triangle(current_vert_count, current_vert_count + 1, current_vert_count + 2);
    vh.add_triangle(current_vert_count + 2, current_vert_count + 3, current_vert_count);
}

/// port: Graphic.OnPopulateMesh
pub fn graphic_populate_mesh(g: &GraphicGeometry, vh: &mut VertexHelper) {
    let r = g.pixel_adjusted_rect;
    let vector = [r.x, r.y, r.x + r.width, r.y + r.height];
    let color = color32(g.color);
    vh.clear();
    vh.add_vert([vector[0], vector[1], 0.0], color, [0.0, 0.0, 0.0, 0.0]);
    vh.add_vert([vector[0], vector[3], 0.0], color, [0.0, 1.0, 0.0, 0.0]);
    vh.add_vert([vector[2], vector[3], 0.0], color, [1.0, 1.0, 0.0, 0.0]);
    vh.add_vert([vector[2], vector[1], 0.0], color, [1.0, 0.0, 0.0, 0.0]);
    vh.add_triangle(0, 1, 2);
    vh.add_triangle(2, 3, 0);
}

impl Image {
    /// port: Image.get_activeSprite
    pub fn active_sprite(&self) -> Option<&Sprite> {
        self.override_sprite.as_ref().or(self.sprite.as_ref())
    }

    /// port: Image.get_hasBorder
    pub fn has_border(&self) -> bool {
        self.active_sprite().is_some_and(|s| {
            let b = s.border;
            b[0] * b[0] + b[1] * b[1] + b[2] * b[2] + b[3] * b[3] > 0.0
        })
    }

    /// port: Image.get_pixelsPerUnit — it also notes the canvas' value for when there is none.
    pub fn pixels_per_unit(&self, canvas_reference_pixels_per_unit: Option<f32>) -> f32 {
        let mut num = 100.0;
        if let Some(sprite) = self.active_sprite() {
            num = sprite.pixels_per_unit;
        }
        if let Some(reference) = canvas_reference_pixels_per_unit {
            self.cached_reference_pixels_per_unit.set(reference);
        }
        num / self.cached_reference_pixels_per_unit.get()
    }

    /// port: Image.get_multipliedPixelsPerUnit
    pub(crate) fn multiplied_pixels_per_unit(&mut self, g: &GraphicGeometry) -> f32 {
        self.pixels_per_unit(g.canvas_reference_pixels_per_unit) * self.pixels_per_unit_multiplier
    }

    /// port: Image.get_preferredWidth
    /// port: Image.get_preferredHeight
    pub fn preferred_size(&self, axis: usize, canvas_reference_pixels_per_unit: Option<f32>) -> f32 {
        let Some(sprite) = self.active_sprite() else { return 0.0 };
        let size = if matches!(self.image_type, ImageType::Sliced | ImageType::Tiled) { sprite.min_size()[axis] } else { sprite.rect.size()[axis] };
        size / self.pixels_per_unit(canvas_reference_pixels_per_unit)
    }

    /// port: Image.set_fillMethod
    pub fn set_fill_method(&mut self, value: FillMethod) {
        if self.fill_method != value {
            self.fill_method = value;
            self.fill_origin = 0;
        }
    }

    /// port: Image.set_fillAmount
    pub fn set_fill_amount(&mut self, value: f32) {
        self.fill_amount = mathf::clamp01(value);
    }

    /// port: Image.set_pixelsPerUnitMultiplier
    pub fn set_pixels_per_unit_multiplier(&mut self, value: f32) {
        self.pixels_per_unit_multiplier = if 0.01 > value { 0.01 } else { value };
    }

    /// port: Image.PreserveSpriteAspectRatio
    fn preserve_sprite_aspect_ratio(rect: &mut Rect, sprite_size: Vec2, pivot: Vec2) {
        let num = sprite_size[0] / sprite_size[1];
        let num2 = rect.width / rect.height;
        if num > num2 {
            let height = rect.height;
            rect.height = rect.width * (1.0 / num);
            rect.y += (height - rect.height) * pivot[1];
        } else {
            let width = rect.width;
            rect.width = rect.height * num;
            rect.x += (width - rect.width) * pivot[0];
        }
    }

    /// port: Image.GetDrawingDimensions
    pub(crate) fn drawing_dimensions(&self, g: &GraphicGeometry, should_preserve_aspect: bool) -> Vec4 {
        let sprite = self.active_sprite();
        let vector = sprite.map_or([0.0; 4], |s| s.padding);
        let sprite_size = sprite.map_or([0.0; 2], |s| [s.rect.width, s.rect.height]);
        let mut rect = g.pixel_adjusted_rect;
        let num = mathf::round_to_int(sprite_size[0]) as f32;
        let num2 = mathf::round_to_int(sprite_size[1]) as f32;
        let vector2 = [vector[0] / num, vector[1] / num2, (num - vector[2]) / num, (num2 - vector[3]) / num2];
        if should_preserve_aspect && sprite_size[0] * sprite_size[0] + sprite_size[1] * sprite_size[1] > 0.0 {
            Self::preserve_sprite_aspect_ratio(&mut rect, sprite_size, g.pivot);
        }
        [rect.x + rect.width * vector2[0], rect.y + rect.height * vector2[1], rect.x + rect.width * vector2[2], rect.y + rect.height * vector2[3]]
    }

    /// port: Image.GetAdjustedBorders
    pub(crate) fn adjusted_borders(mut border: Vec4, g: &GraphicGeometry) -> Vec4 {
        let rect = g.rect.size();
        let adjusted_rect = g.pixel_adjusted_rect.size();
        for i in 0..=1 {
            if rect[i] != 0.0 {
                let num = adjusted_rect[i] / rect[i];
                border[i] *= num;
                border[i + 2] *= num;
            }
            let num2 = border[i] + border[i + 2];
            if adjusted_rect[i] < num2 && num2 != 0.0 {
                let num = adjusted_rect[i] / num2;
                border[i] *= num;
                border[i + 2] *= num;
            }
        }
        border
    }

    /// port: Image.OnPopulateMesh — true when Unity logs "Too many sprite tiles".
    pub fn on_populate_mesh(&mut self, g: &GraphicGeometry, to_fill: &mut VertexHelper) -> bool {
        if self.active_sprite().is_none() {
            graphic_populate_mesh(g, to_fill);
            return false;
        }
        match self.image_type {
            ImageType::Simple => self.generate_simple_sprite(g, to_fill, self.preserve_aspect),
            ImageType::Sliced => self.generate_sliced_sprite(g, to_fill),
            ImageType::Tiled => return self.generate_tiled_sprite(g, to_fill),
            ImageType::Filled => self.generate_filled_sprite(g, to_fill, self.preserve_aspect),
        }
        false
    }

    /// port: Image.GenerateSimpleSprite
    fn generate_simple_sprite(&self, g: &GraphicGeometry, vh: &mut VertexHelper, preserve_aspect: bool) {
        let d = self.drawing_dimensions(g, preserve_aspect);
        let vector = self.active_sprite().map_or([0.0; 4], |s| s.outer_uv);
        let color = color32(g.color);
        vh.clear();
        vh.add_vert([d[0], d[1], 0.0], color, [vector[0], vector[1], 0.0, 0.0]);
        vh.add_vert([d[0], d[3], 0.0], color, [vector[0], vector[3], 0.0, 0.0]);
        vh.add_vert([d[2], d[3], 0.0], color, [vector[2], vector[3], 0.0, 0.0]);
        vh.add_vert([d[2], d[1], 0.0], color, [vector[2], vector[1], 0.0, 0.0]);
        vh.add_triangle(0, 1, 2);
        vh.add_triangle(2, 3, 0);
    }

    /// port: Image.GenerateSlicedSprite
    fn generate_sliced_sprite(&mut self, g: &GraphicGeometry, to_fill: &mut VertexHelper) {
        if !self.has_border() {
            return self.generate_simple_sprite(g, to_fill, false);
        }
        let (outer, inner, mut padding, border) = self.active_sprite().map_or(([0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4]), |s| (s.outer_uv, s.inner_uv, s.padding, s.border));
        let r = g.pixel_adjusted_rect;
        let per_unit = self.multiplied_pixels_per_unit(g);
        let adjusted_borders = Self::adjusted_borders(border.map(|v| v / per_unit), g);
        let per_unit = self.multiplied_pixels_per_unit(g);
        padding = padding.map(|v| v / per_unit);
        let mut vert: [Vec2; 4] = [
            [padding[0], padding[1]],
            [adjusted_borders[0], adjusted_borders[1]],
            [r.width - adjusted_borders[2], r.height - adjusted_borders[3]],
            [r.width - padding[2], r.height - padding[3]],
        ];
        for v in &mut vert {
            v[0] += r.x;
            v[1] += r.y;
        }
        let uv: [Vec2; 4] = [[outer[0], outer[1]], [inner[0], inner[1]], [inner[2], inner[3]], [outer[2], outer[3]]];
        let color = color32(g.color);
        to_fill.clear();
        for j in 0..3 {
            let num = j + 1;
            for k in 0..3 {
                if self.fill_center || j != 1 || k != 1 {
                    let num2 = k + 1;
                    if !(vert[num][0] - vert[j][0] <= 0.0) && !(vert[num2][1] - vert[k][1] <= 0.0) {
                        add_quad(to_fill, [vert[j][0], vert[k][1]], [vert[num][0], vert[num2][1]], color, [uv[j][0], uv[k][1]], [uv[num][0], uv[num2][1]]);
                    }
                }
            }
        }
    }
}
