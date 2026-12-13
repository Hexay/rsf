//! Property setters of Image, RawImage, MaskableGraphic and the Shadow family on a component in the tree:
//! the store (image.rs, effects.rs) plus what each marks dirty.

use rsf_unity::mathf;

use crate::effects::{MeshEffect, RawImage, Shadow};
use crate::graphic::{Color, GraphicSource};
use crate::image::{FillMethod, Image, ImageType};
use crate::sprite::{Sprite, Texture};
use crate::tree::{CompId, Kind, Rect, Ui, Vec2};
use crate::utility::set_struct;

/// An Image property whose setter marks the vertices dirty.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ImageProperty {
    Type(ImageType),
    PreserveAspect(bool),
    FillCenter(bool),
    FillMethod(FillMethod),
    FillAmount(f32),
    FillClockwise(bool),
    FillOrigin(i32),
    PixelsPerUnitMultiplier(f32),
}

/// A Shadow / Outline property.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShadowProperty {
    EffectColor(Color),
    EffectDistance(Vec2),
    UseGraphicAlpha(bool),
}

/// port: SetPropertyUtility.SetStruct — for a type whose `Equals` is `==`.
fn set<T: PartialEq>(current_value: &mut T, new_value: T) -> bool {
    if *current_value == new_value {
        return false;
    }
    *current_value = new_value;
    true
}

impl Ui {
    fn image_mut(&mut self, c: CompId) -> &mut Image {
        match &mut self.graphic_mut(c).source {
            GraphicSource::Image(image) => image,
            GraphicSource::RawImage(_) => panic!("not an Image"),
        }
    }

    fn raw_image_mut(&mut self, c: CompId) -> &mut RawImage {
        match &mut self.graphic_mut(c).source {
            GraphicSource::RawImage(raw) => raw,
            GraphicSource::Image(_) => panic!("not a RawImage"),
        }
    }

    /// port: Image.set_type
    /// port: Image.set_preserveAspect
    /// port: Image.set_fillCenter
    /// port: Image.set_fillMethod
    /// port: Image.set_fillAmount
    /// port: Image.set_fillClockwise
    /// port: Image.set_fillOrigin
    /// port: Image.set_pixelsPerUnitMultiplier
    pub fn image_set(&mut self, c: CompId, property: ImageProperty) {
        let image = self.image_mut(c);
        let changed = match property {
            ImageProperty::Type(value) => set(&mut image.image_type, value),
            ImageProperty::PreserveAspect(value) => set(&mut image.preserve_aspect, value),
            ImageProperty::FillCenter(value) => set(&mut image.fill_center, value),
            ImageProperty::FillMethod(value) => {
                let changed = image.fill_method != value;
                image.set_fill_method(value);
                changed
            }
            ImageProperty::FillAmount(value) => set_struct(&mut image.fill_amount, mathf::clamp01(value)),
            ImageProperty::FillClockwise(value) => set(&mut image.fill_clockwise, value),
            ImageProperty::FillOrigin(value) => set(&mut image.fill_origin, value),
            ImageProperty::PixelsPerUnitMultiplier(value) => {
                image.set_pixels_per_unit_multiplier(value);
                true
            }
        };
        if changed {
            self.graphic_set_vertices_dirty(c);
        }
    }

    /// `Image.fillAmount = value`
    pub fn image_set_fill_amount(&mut self, c: CompId, value: f32) {
        self.image_set(c, ImageProperty::FillAmount(value));
    }

    /// port: Image.set_sprite — a sprite of the same size skips the layout mark, one on the same texture the material one.
    pub fn image_set_sprite(&mut self, c: CompId, value: Option<Sprite>) {
        let size = |sprite: &Option<Sprite>| sprite.as_ref().map_or([0.0; 2], |s| s.rect.size());
        let texture = |sprite: &Option<Sprite>| sprite.as_ref().and_then(|s| s.texture).map(|t| t.id);
        let (skip_layout, skip_material) = match &self.image_mut(c).sprite {
            Some(sprite) => {
                if value.as_ref().map(|v| v.id) == Some(sprite.id) {
                    return;
                }
                let [x, y] = sprite.rect.size();
                let [value_x, value_y] = size(&value);
                // Vector2.Equals: per component, NaN equal to NaN.
                let same = |a: f32, b: f32| a == b || (a.is_nan() && b.is_nan());
                (same(x, value_x) && same(y, value_y), sprite.texture.map(|t| t.id) == texture(&value))
            }
            None => {
                if value.is_none() {
                    return;
                }
                let [x, y] = size(&value);
                // Vector2 ==: approximate.
                (x * x + y * y < 9.999_999_4e-11, texture(&value).is_none())
            }
        };
        let g = self.graphic_mut(c);
        (g.skip_layout_update, g.skip_material_update) = (skip_layout, skip_material);
        self.image_mut(c).sprite = value;
        self.graphic_set_all_dirty(c);
    }

    /// port: Image.set_overrideSprite
    /// port: SetPropertyUtility.SetClass
    pub fn image_set_override_sprite(&mut self, c: CompId, value: Option<Sprite>) {
        let current_value = &mut self.image_mut(c).override_sprite;
        if current_value.as_ref().map(|s| s.id) == value.as_ref().map(|s| s.id) {
            return;
        }
        *current_value = value;
        self.graphic_set_all_dirty(c);
    }

    /// port: RawImage.set_texture
    pub fn raw_image_set_texture(&mut self, c: CompId, value: Option<Texture>) {
        let raw = self.raw_image_mut(c);
        if raw.texture.map(|t| t.id) != value.map(|t| t.id) {
            raw.texture = value;
            self.graphic_set_vertices_dirty(c);
            self.graphic_set_material_dirty(c);
        }
    }

    /// `RawImage.uvRect = value`
    pub fn raw_image_set_uv_rect(&mut self, c: CompId, value: Rect) {
        if self.raw_image_mut(c).set_uv_rect(value) {
            self.graphic_set_vertices_dirty(c);
        }
    }

    /// port: MaskableGraphic.set_maskable — the clip parent is not looked up again here.
    pub fn graphic_set_maskable(&mut self, c: CompId, value: bool) {
        if value != self.graphic(c).maskable {
            let g = self.graphic_mut(c);
            (g.masking.should_recalculate_stencil, g.maskable) = (true, value);
            self.clip.graphics.get_mut(&c.node).unwrap().maskable = value;
            self.graphic_set_material_dirty(c);
        }
    }

    /// port: Shadow.set_effectColor
    /// port: Shadow.set_useGraphicAlpha
    /// `Shadow.effectDistance = value`
    pub fn shadow_set(&mut self, c: CompId, property: ShadowProperty) {
        let Kind::MeshEffect(MeshEffect::Shadow(shadow) | MeshEffect::Outline(shadow)) = &mut self.comp_mut(c).kind else { panic!("not a Shadow") };
        let shadow: &mut Shadow = shadow;
        let changed = match property {
            ShadowProperty::EffectColor(value) => {
                shadow.effect_color = value;
                true
            }
            ShadowProperty::EffectDistance(value) => shadow.set_effect_distance(value),
            ShadowProperty::UseGraphicAlpha(value) => {
                shadow.use_graphic_alpha = value;
                true
            }
        };
        if changed {
            self.mesh_effect_set_graphic_dirty(c);
        }
    }
}
