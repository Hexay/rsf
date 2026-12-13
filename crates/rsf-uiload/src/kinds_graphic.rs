//! UnityEngine.UI's graphics, mesh effects and masks from their serialized fields.

use rsf_ugui::*;

use crate::fields::{Fields, set};

fn image(f: &mut Fields<'_>) -> Image {
    use FillMethod::*;
    let mut image = Image::default();
    set(&mut image.sprite, f.sprite("m_Sprite"));
    set(&mut image.image_type, f.pick("m_Type", &[ImageType::Simple, ImageType::Sliced, ImageType::Tiled, ImageType::Filled]));
    set(&mut image.preserve_aspect, f.flag("m_PreserveAspect"));
    set(&mut image.fill_center, f.flag("m_FillCenter"));
    set(&mut image.fill_method, f.pick("m_FillMethod", &[Horizontal, Vertical, Radial90, Radial180, Radial360]));
    set(&mut image.fill_amount, f.float("m_FillAmount"));
    set(&mut image.fill_clockwise, f.flag("m_FillClockwise"));
    set(&mut image.fill_origin, f.int("m_FillOrigin"));
    set(&mut image.pixels_per_unit_multiplier, f.float("m_PixelsPerUnitMultiplier"));
    image
}

fn raw_image(f: &mut Fields<'_>) -> RawImage {
    let mut raw = RawImage::default();
    set(&mut raw.texture, f.texture("m_Texture"));
    if let Some([x, y, width, height]) = f.rect4("m_UVRect") {
        raw.uv_rect = Rect { x, y, width, height };
    }
    raw
}

fn shadow(f: &mut Fields<'_>) -> Shadow {
    let mut shadow = Shadow::default();
    set(&mut shadow.effect_color, f.color("m_EffectColor"));
    set(&mut shadow.effect_distance, f.xy("m_EffectDistance"));
    set(&mut shadow.use_graphic_alpha, f.flag("m_UseGraphicAlpha"));
    shadow
}

/// The `Kind` of a graphic, mesh effect or mask class; `None` = not one of them.
pub fn kind(class: &str, f: &mut Fields<'_>) -> Option<Kind> {
    Some(match class {
        "Image" | "RawImage" => {
            let source = if class == "Image" { GraphicSource::Image(image(f)) } else { GraphicSource::RawImage(raw_image(f)) };
            let mut graphic = Graphic::new(source);
            set(&mut graphic.color, f.color("m_Color"));
            set(&mut graphic.maskable, f.flag("m_Maskable"));
            Kind::Graphic(graphic)
        }
        "Shadow" => Kind::MeshEffect(MeshEffect::Shadow(shadow(f))),
        "Outline" => Kind::MeshEffect(MeshEffect::Outline(shadow(f))),
        "PositionAsUV1" => Kind::MeshEffect(MeshEffect::PositionAsUv1),
        "FlexGraphicTransform" => {
            let mut t = GraphicTransform::default();
            set(&mut t.origin[0], f.float("OriginX"));
            set(&mut t.origin[1], f.float("OriginY"));
            set(&mut t.translate[0], f.float("TranslateX"));
            set(&mut t.translate[1], f.float("TranslateY"));
            set(&mut t.scale[0], f.float("ScaleX"));
            set(&mut t.scale[1], f.float("ScaleY"));
            set(&mut t.rotate, f.float("Rotate"));
            Kind::MeshEffect(MeshEffect::GraphicTransform(t))
        }
        "RectMask2D" => {
            let padding = f.floats("m_Padding", ["x", "y", "z", "w"]).unwrap_or_default();
            let softness = f.nested("m_Softness", |s| [s.int("m_X").unwrap_or(0), s.int("m_Y").unwrap_or(0)]).unwrap_or_default();
            Kind::RectMask2D(RectMask2D::new(padding, softness))
        }
        "Mask" => {
            let mut mask = Mask::default();
            set(&mut mask.show_mask_graphic, f.flag("m_ShowMaskGraphic"));
            Kind::Mask(mask)
        }
        _ => return None,
    })
}
