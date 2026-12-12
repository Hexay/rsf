//! `ShaderUtilities`: the padding a material's SDF effects need around a glyph quad.
//!
//! Vector-valued properties (`_IsoPerimeter`, `_UnderlayOffset`, `_ClipRect`) are not in the material
//! model, so their branches never run.

use crate::font::Material;
use crate::types::{max, min};

const CLAMP: f32 = 1.0;

/// port: ShaderUtilities.UpdateShaderRatios
pub fn update_shader_ratios(mat: &mut Material) {
    let ratios_on = !mat.keywords.contains("RATIOS_OFF");
    if !(mat.has_property("_GradientScale") && mat.has_property("_FaceDilate")) {
        return;
    }
    let gradient_scale = mat.float("_GradientScale");
    let face_dilate = mat.float("_FaceDilate");
    let outline_width = mat.float("_OutlineWidth");
    let outline_softness = mat.float("_OutlineSoftness");
    let weight = max(mat.float("_WeightNormal"), mat.float("_WeightBold")) / 4.0;
    let mut range = max(1.0, weight + face_dilate + outline_width + outline_softness);
    let ratio_a = if ratios_on { (gradient_scale - CLAMP) / (gradient_scale * range) } else { 1.0 };
    mat.floats.insert("_ScaleRatioA".to_owned(), ratio_a);
    if mat.has_property("_GlowOffset") {
        let glow_offset = mat.float("_GlowOffset");
        let glow_outer = mat.float("_GlowOuter");
        let spread = (weight + face_dilate) * (gradient_scale - CLAMP);
        range = max(1.0, glow_offset + glow_outer);
        let ratio_b = if ratios_on { max(0.0, gradient_scale - CLAMP - spread) / (gradient_scale * range) } else { 1.0 };
        mat.floats.insert("_ScaleRatioB".to_owned(), ratio_b);
    }
    if mat.has_property("_UnderlayOffsetX") {
        let offset_x = mat.float("_UnderlayOffsetX");
        let offset_y = mat.float("_UnderlayOffsetY");
        let dilate = mat.float("_UnderlayDilate");
        let softness = mat.float("_UnderlaySoftness");
        let spread = (weight + face_dilate) * (gradient_scale - CLAMP);
        range = max(1.0, max(offset_x.abs(), offset_y.abs()) + dilate + softness);
        let ratio_c = if ratios_on { max(0.0, gradient_scale - CLAMP - spread) / (gradient_scale * range) } else { 1.0 };
        mat.floats.insert("_ScaleRatioC".to_owned(), ratio_c);
    }
}

/// port: ShaderUtilities.IsMaskingEnabled
pub fn is_masking_enabled(material: &Material) -> bool {
    material.has_property("_ClipRect") && ["MASK_SOFT", "MASK_HARD", "MASK_TEX"].iter().any(|k| material.keywords.contains(*k))
}

/// port: ShaderUtilities.GetPadding(Material, bool, bool)
pub fn get_padding(material: &mut Material, enable_extra_padding: bool, _is_bold: bool) -> f32 {
    let mut extra: i32 = if enable_extra_padding { 4 } else { 0 };
    if !material.has_property("_GradientScale") {
        if material.has_property("_Padding") {
            extra += material.float("_Padding") as i32;
        }
        return extra as f32 + 1.0;
    }
    let mut pad = [0.0f32; 4];
    let mut face_dilate = 0.0;
    let mut outline_softness = 0.0;
    let mut outline_width = 0.0;
    let mut ratio_a = 0.0;
    let mut ratio_b = 0.0;
    let mut ratio_c = 0.0;
    let mut glow_offset = 0.0;
    let mut glow_outer = 0.0;
    update_shader_ratios(material);
    if material.has_property("_ScaleRatioA") {
        ratio_a = material.float("_ScaleRatioA");
    }
    if material.has_property("_FaceDilate") {
        face_dilate = material.float("_FaceDilate") * ratio_a;
    }
    if material.has_property("_OutlineSoftness") {
        outline_softness = material.float("_OutlineSoftness") * ratio_a;
    }
    if material.has_property("_OutlineWidth") {
        outline_width = material.float("_OutlineWidth") * ratio_a;
    }
    let mut uniform = outline_width + outline_softness + face_dilate;
    if material.has_property("_GlowOffset") && material.keywords.contains("GLOW_ON") {
        if material.has_property("_ScaleRatioB") {
            ratio_b = material.float("_ScaleRatioB");
        }
        glow_offset = material.float("_GlowOffset") * ratio_b;
        glow_outer = material.float("_GlowOuter") * ratio_b;
    }
    uniform = max(uniform, face_dilate + glow_offset + glow_outer);
    if material.has_property("_UnderlaySoftness") && material.keywords.contains("UNDERLAY_ON") {
        if material.has_property("_ScaleRatioC") {
            ratio_c = material.float("_ScaleRatioC");
        }
        let mut offset_x = 0.0;
        let mut offset_y = 0.0;
        let mut dilate = 0.0;
        let mut softness = 0.0;
        if material.has_property("_UnderlayOffsetX") {
            offset_x = material.float("_UnderlayOffsetX") * ratio_c;
            offset_y = material.float("_UnderlayOffsetY") * ratio_c;
            dilate = material.float("_UnderlayDilate") * ratio_c;
            softness = material.float("_UnderlaySoftness") * ratio_c;
        }
        pad[0] = max(pad[0], face_dilate + dilate + softness - offset_x);
        pad[1] = max(pad[1], face_dilate + dilate + softness - offset_y);
        pad[2] = max(pad[2], face_dilate + dilate + softness + offset_x);
        pad[3] = max(pad[3], face_dilate + dilate + softness + offset_y);
    }
    let gradient_scale = material.float("_GradientScale");
    for side in &mut pad {
        *side = max(*side, uniform);
        *side += extra as f32;
        *side = min(*side, 1.0);
        *side *= gradient_scale;
    }
    uniform = max(pad[0], pad[1]);
    uniform = max(pad[2], uniform);
    uniform = max(pad[3], uniform);
    uniform + 1.25
}
