//! Rust/Standard (metallic) and Rust/Standard (Specular setup), plus their variants (Cloth, Wind,
//! Decal, ...). The base surface here is shared by the blend families.

use super::props::Props;
use super::state;
use super::surface::{Detail, Family, Surface, VertexApply, Workflow};
use rsf_assets::upload::Role;

pub fn map(p: &mut Props<'_, '_, '_>, specular_setup: bool) -> Surface {
    let mut s = base(p, Family::Standard, specular_setup);
    s.detail = detail(p, s.specular());
    s
}

/// Everything Unity's Standard inputs define: albedo, normal, metallic or specular, occlusion,
/// emission, vertex colour application, alpha, culling and queue.
pub fn base(p: &mut Props<'_, '_, '_>, family: Family, specular_setup: bool) -> Surface {
    let mut s = Surface::new(family);
    s.tint = p.color("_Color");
    s.albedo = p.texture("_MainTex", Role::Color);
    if let Some(t) = s.albedo {
        s.main_st = t.st;
    }
    s.normal = p.texture("_BumpMap", Role::Normal).map(|t| t.image);
    s.normal_scale = p.float("_BumpScale");
    workflow(p, &mut s, specular_setup);
    transmission(p, &mut s);
    s.occlusion = p.texture("_OcclusionMap", Role::Color).map(|t| t.image);
    // Without a map these are inert (white occlusion); read either way.
    s.occlusion_strength = p.float("_OcclusionStrength");
    s.occlusion_uv1 = p.float("_OcclusionUVSet") > 0.5;
    emission(p, &mut s);
    s.vertex_color = vertex_apply(p, "_ApplyVertexColor", "_ApplyVertexColorStrength");
    s.vertex_alpha = vertex_apply(p, "_ApplyVertexAlpha", "_ApplyVertexAlphaStrength");
    reflection_occlusion(p, &mut s);
    s.alpha = state::alpha(p);
    s.cull = state::cull(p);
    s.back_normal = state::double_sided(p);
    s.queue = state::queue(p);
    s
}

fn workflow(p: &mut Props<'_, '_, '_>, s: &mut Surface, specular_setup: bool) {
    p.keyword("_MATERIALTYPE_STANDARD");
    let spec_color = p.keyword("_MATERIALTYPE_SPECULAR_COLOR");
    let smoothness = p.float("_Glossiness");
    if specular_setup || spec_color {
        let [r, g, b, _] = p.color("_SpecColor");
        s.mask = p.texture("_SpecGlossMap", Role::Color).map(|t| t.image);
        s.workflow = Workflow::Specular {
            color: [r, g, b],
            smoothness,
        };
    } else {
        p.mark(&["_SpecColor", "_SpecGlossMap"]); // read only by the specular-colour variant
        s.mask = p.texture("_MetallicGlossMap", Role::Color).map(|t| t.image);
        s.workflow = Workflow::Metallic {
            metallic: p.float("_Metallic"),
            smoothness,
        };
    }
}

/// `_MATERIALTYPE_TRANSMISSION` as Bevy's (thin) diffuse transmission; the map and thick mode
/// are not modelled.
fn transmission(p: &mut Props<'_, '_, '_>, s: &mut Surface) {
    if !p.keyword("_MATERIALTYPE_TRANSMISSION") {
        return;
    }
    let [r, g, b, _] = p.color("_TransmissionColor");
    s.translucency = ([r, g, b].map(srgb_to_linear).iter().sum::<f32>() / 3.0).clamp(0.0, 1.0);
    if p.peek_float("_TransmissionMode") == 0.0 {
        p.mark(&["_TransmissionMode"]);
    }
}

fn emission(p: &mut Props<'_, '_, '_>, s: &mut Surface) {
    p.keyword("_EMISSIONMODE_DEFAULT");
    if !p.keyword("_EMISSION") {
        return;
    }
    emission_color(p, s);
    s.emission_map = p.texture("_EmissionMap", Role::Color);
    // The map shares the main tiling unless Rust's independent-tiling keyword is on.
    if !p.keyword("_INDEPENDENT_EMISSION_TILING_OFFSET")
        && let Some(t) = &mut s.emission_map
    {
        t.st = s.main_st;
    }
    s.emission_mask = p.texture("_EmissionMask", Role::Color);
    if p.declared("_EmissionUVSec") {
        s.emission_uv1 = p.float("_EmissionUVSec") > 0.5;
    }
    if p.declared("_EmissionFresnel") && p.flag("_EmissionFresnel") {
        let power = p.float("_EmissionFresnelPower");
        let invert = p.declared("_EmissionFresnelInvert") && p.flag("_EmissionFresnelInvert");
        s.emission_fresnel = Some((power, invert));
    }
}

/// `_EmissionColor` as uploaded: Unity sends [HDR] colours unconverted
/// (foliage::base_color_multiplier's capture), others sRGB-decoded.
pub fn emission_color(p: &mut Props<'_, '_, '_>, s: &mut Surface) {
    let [r, g, b, _] = p.color("_EmissionColor");
    s.emission_raw = p.sh.and_then(|sh| sh.prop("_EmissionColor")).is_some_and(|q| q.is_hdr());
    s.emission = Some(if s.emission_raw { [r, g, b] } else { [r, g, b].map(srgb_to_linear) });
}

/// Unity's Mathf.GammaToLinearSpace: the sRGB curve below 1, pow 2.2 from 1 up.
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else if c < 1.0 {
        ((c + 0.055) / 1.055).powf(2.4)
    } else {
        c.powf(2.2)
    }
}

/// `Enum(Off,0,Albedo,1,AO,2)` plus its strength slider.
fn vertex_apply(p: &mut Props<'_, '_, '_>, mode: &str, strength: &str) -> VertexApply {
    if p.sh.and_then(|s| s.prop(mode)).is_none() {
        return VertexApply::Off;
    }
    match p.float(mode) as i32 { // as-ok: render
        1 => VertexApply::Albedo(p.float(strength)),
        2 => VertexApply::Occlusion(p.float(strength)),
        _ => VertexApply::Off,
    }
}

/// Rust's environment-reflection occlusion (occlusion map on reflections) and horizon fade.
fn reflection_occlusion(p: &mut Props<'_, '_, '_>, s: &mut Surface) {
    s.env_occlusion = p.float("_EnvReflOcclusionStrength");
    s.horizon_fade = p.float("_EnvReflHorizonFade");
}

/// Rust's detail layer (`_DETAILLAYER_ON`): tinted albedo (MULX2 or LERP), normal, occlusion and
/// metallic/smoothness overlay under `_DetailMask` (see `rust_surface_layers.wesl`). This is the
/// sedan's paint: `_DetailColor` under the body's mask. `_DETAIL_MATGLOSSMAP` is not modelled.
pub fn detail(p: &mut Props<'_, '_, '_>, specular: bool) -> Option<Detail> {
    if !p.keyword("_DETAILLAYER_ON") {
        return None;
    }
    let lerp = p.float("_DetailBlendType") > 0.5;
    // Uploaded as serialized in either mode (vanilla's GPU frames: -1 under MULX2); only LERP
    // reads it. -1 sets every bit.
    let blend_flags = p.float("_DetailBlendFlags") as i32 as u32; // as-ok: render
    let occlusion = p
        .texture("_DetailOcclusionMap", Role::Color)
        .map(|t| t.image);
    Some(Detail {
        albedo: p.texture("_DetailAlbedoMap", Role::Color),
        st: p.st("_DetailAlbedoMap"),
        normal: p.texture("_DetailNormalMap", Role::Normal),
        normal_scale: p.float("_DetailNormalMapScale"),
        mask: p.texture("_DetailMask", Role::Color).map(|t| t.image),
        color: p.color("_DetailColor"),
        lerp,
        blend_flags,
        uv1: p.float("_UVSec") > 0.5,
        // Shaders can declare both; the workflow picks (train_track: metallic, Specular 0).
        overlay_metallic: if specular && p.declared("_DetailOverlaySpecular") {
            p.float("_DetailOverlaySpecular")
        } else {
            p.float("_DetailOverlayMetallic")
        },
        overlay_smoothness: p.float("_DetailOverlaySmoothness"),
        occlusion,
        occlusion_alpha: false,
        occlusion_strength: p.float("_DetailOcclusionStrength"),
        four_way: None,
    })
}
