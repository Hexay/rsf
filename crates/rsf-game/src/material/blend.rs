//! Layered Rust shaders: Blend 4-Way (three layers on vertex R/G/B), Blend Layer (one layer from
//! the `_Detail*` slots on a vertex channel) and Terrain Blend (base + detail; the terrain meld
//! needs the terrain and is left to the custom pipeline).

use super::props::Props;
use super::standard::{base, detail};
use super::surface::{Channel, Family, FourWayDetail, Layer, Surface};
use rsf_assets::upload::Role;

pub fn four_way(p: &mut Props<'_, '_, '_>, specular_setup: bool) -> Surface {
    let mut s = base(p, Family::Blend4Way, specular_setup);
    if p.peek_float("_AlbedoTintMask") == 0.0 {
        p.mark(&["_AlbedoTintMask"]);
    }
    for (i, channel) in [(1, Channel::R), (2, Channel::G), (3, Channel::B)] {
        if !p.keyword(&format!("_BLENDLAYER{i}_ON")) {
            p.mark_inert_prefix(&format!("_BlendLayer{i}_"));
            p.mark(&[&format!("_LAYER{i}_METALLICGLOSSMAP")]);
            continue;
        }
        let k = |suffix: &str| format!("_BlendLayer{i}_{suffix}");
        let gloss_map = p.keyword(&format!("_LAYER{i}_METALLICGLOSSMAP"));
        let slots = LayerSlots {
            albedo: k("AlbedoMap"),
            color: k("Color"),
            normal: k("NormalMap"),
            normal_scale: k("NormalMapScale"),
            metal_gloss: gloss_map.then(|| k("MetallicGlossMap")),
            metallic: k("Metallic"),
            smoothness: k("Glossiness"),
            height: k("BlendMaskMap"),
            invert: k("BlendMaskMapInvert"),
            factor: k("BlendFactor"),
            falloff: k("BlendFalloff"),
            uv_set: k("UVSet"),
            mask_uv_set: k("BlendMaskUVSet"),
        };
        let mut l = layer(p, &slots, channel);
        l.tint_mask = p.flag(&k("AlbedoTintMask"));
        s.layers.push(l);
    }
    s.detail = detail(p);
    if let Some(d) = s.detail.as_mut() {
        d.four_way = Some(FourWayDetail {
            mask_st: p.st("_DetailMask"),
            factor: p.float("_DetailLayer_BlendFactor"),
            falloff: p.float("_DetailLayer_BlendFalloff"),
            after_layers: !p.flag("_DetailApplyBeforeBlendLayers"),
        });
    }
    s
}

/// The layer always runs: every compiled variant has `_DETAILBLENDLAYER_ON`, whatever the
/// material's keywords say.
pub fn blend_layer(p: &mut Props<'_, '_, '_>, specular_setup: bool) -> Surface {
    let mut s = base(p, Family::BlendLayer, specular_setup);
    p.keyword("_DETAILBLENDLAYER_ON");
    let channel = if p.float("_DetailBlendMaskVertexSource") > 0.5 {
        Channel::R
    } else {
        Channel::A
    };
    let gloss_map = p.keyword("_DETAIL_METALLICGLOSSMAP");
    let slots = LayerSlots {
        albedo: "_DetailAlbedoMap".into(),
        color: "_DetailColor".into(),
        normal: "_DetailNormalMap".into(),
        normal_scale: "_DetailNormalMapScale".into(),
        metal_gloss: gloss_map.then(|| "_DetailMetallicGlossMap".into()),
        metallic: "_DetailMetallic".into(),
        smoothness: "_DetailGlossiness".into(),
        height: "_DetailBlendMaskMap".into(),
        invert: "_DetailBlendMaskMapInvert".into(),
        factor: "_DetailBlendFactor".into(),
        falloff: "_DetailBlendFalloff".into(),
        uv_set: "_UVSec".into(),
        mask_uv_set: "_DetailBlendMaskUVSet".into(),
    };
    let mut l = layer(p, &slots, channel);
    // The vertex stage's tint is `_DetailColor` at source 0 (tint map / set colour unmodelled).
    if p.peek_float("_DetailTintSource") == 0.0 {
        p.mark(&["_DetailTintSource"]);
    }
    l.weight_scale = l.color[3];
    l.add_low_freq = p.flag("_DetailBlendMaskAddLowFreq");
    l.occlusion_override = p.float("_DetailBlendOverrideBaseOcclusion");
    s.layers.push(l);
    s
}

pub fn terrain_blend(p: &mut Props<'_, '_, '_>, specular_setup: bool) -> Surface {
    let mut s = base(p, Family::TerrainBlend, specular_setup);
    s.detail = detail(p);
    s
}

/// Property names of one layer.
struct LayerSlots {
    albedo: String,
    color: String,
    normal: String,
    normal_scale: String,
    metal_gloss: Option<String>,
    metallic: String,
    smoothness: String,
    height: String,
    invert: String,
    factor: String,
    falloff: String,
    uv_set: String,
    mask_uv_set: String,
}

/// Unity UV set 0..=3 (`Enum(UV0,0,UV1,1,UV2,2,UV3,3)`).
fn uv_set(p: &mut Props<'_, '_, '_>, name: &str) -> u8 {
    p.float(name).clamp(0.0, 3.0) as u8
}

/// The layer's shared inputs; family-specific fields keep their neutral values.
fn layer(p: &mut Props<'_, '_, '_>, n: &LayerSlots, channel: Channel) -> Layer {
    let metal_gloss = n
        .metal_gloss
        .as_deref()
        .and_then(|name| p.texture(name, Role::Color));
    Layer {
        albedo: p.texture(&n.albedo, Role::Color),
        st: p.st(&n.albedo),
        color: p.color(&n.color),
        tint_mask: false,
        normal: p.texture(&n.normal, Role::Normal),
        normal_scale: p.float(&n.normal_scale),
        metal_gloss,
        metallic: p.float(&n.metallic),
        smoothness: p.float(&n.smoothness),
        height: p.texture(&n.height, Role::Color),
        invert: p.flag(&n.invert),
        factor: p.float(&n.factor),
        falloff: p.float(&n.falloff),
        channel,
        weight_scale: 1.0,
        uv_set: uv_set(p, &n.uv_set),
        mask_uv_set: uv_set(p, &n.mask_uv_set),
        add_low_freq: false,
        occlusion_override: 0.0,
    }
}
