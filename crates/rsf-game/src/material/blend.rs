//! Layered Rust shaders: Blend 4-Way (three layers on vertex R/G/B), Blend Layer (one layer from
//! the `_Detail*` slots on a vertex channel) and Terrain Blend (two detail layers, melded onto
//! the terrain).

use super::props::Props;
use super::standard::{base, detail};
use super::surface::{
    Channel, Detail, Family, FourWayDetail, Layer, Surface, TerrainLayer, TerrainSource,
};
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
    s.detail = detail(p, s.specular());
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

/// Base, detail and secondary detail (each detail's occlusion is its albedo's alpha), then the
/// terrain layer (`terrain_layer.rs`).
pub fn terrain_blend(p: &mut Props<'_, '_, '_>, specular_setup: bool) -> Surface {
    let mut s = base(p, Family::TerrainBlend, specular_setup);
    p.mark(&["_DetailAlbedoMapScroll"]);
    s.detail = detail(p, s.specular()).map(|mut d| {
        d.occlusion = d.albedo.map(|t| t.image);
        d.occlusion_alpha = true;
        d
    });
    s.detail2 = secondary_detail(p);
    s.terrain_layer = terrain_layer(p);
    s
}

fn secondary_detail(p: &mut Props<'_, '_, '_>) -> Option<Detail> {
    if !p.keyword("_SECONDARYDETAILLAYER_ON") {
        return None;
    }
    let k = |suffix: &str| format!("_SecondaryDetail_{suffix}");
    p.mark(&["_SecondaryDetailLayer", &k("AlbedoMapScroll")]);
    let lerp = p.float(&k("BlendType")) > 0.5;
    let blend_flags = if lerp {
        p.float(&k("BlendFlags")) as i32 as u32 // as-ok: render
    } else {
        p.mark(&[&k("BlendFlags")]);
        0
    };
    let albedo = p.texture(&k("AlbedoMap"), Role::Color);
    Some(Detail {
        albedo,
        st: p.st(&k("AlbedoMap")),
        normal: p.texture(&k("NormalMap"), Role::Normal),
        normal_scale: p.float(&k("NormalMapScale")),
        mask: p.texture(&k("Mask"), Role::Color).map(|t| t.image),
        color: p.color(&k("Color")),
        lerp,
        blend_flags,
        uv1: p.float(&k("UVSet")) > 0.5,
        overlay_metallic: p.float(&k("OverlaySpecular")),
        overlay_smoothness: p.float(&k("OverlaySmoothness")),
        occlusion: albedo.map(|t| t.image),
        occlusion_alpha: true,
        occlusion_strength: p.float(&k("OcclusionStrength")),
        four_way: None,
    })
}

fn terrain_layer(p: &mut Props<'_, '_, '_>) -> Option<TerrainLayer> {
    if !p.keyword("_TERRAINLAYER_ON") {
        return None;
    }
    p.mark(&["_TerrainLayer", "_TerrainLayer_BlendType"]);
    let source = if p.keyword("_TERRAINLAYER_BLEND_VERTEXALPHA") {
        TerrainSource::VertexAlpha
    } else if p.keyword("_TERRAINLAYER_BLEND_VERTEXCOLOR") {
        TerrainSource::VertexRed
    } else if p.keyword("_TERRAINLAYER_BLEND_MASK") {
        TerrainSource::Mask
    } else {
        TerrainSource::Height
    };
    let [x, y, z, _] = p.color("_TerrainLayer_WorldDirection");
    let mask = source == TerrainSource::Mask;
    Some(TerrainLayer {
        source,
        factor: p.float("_TerrainLayer_BlendFactor"),
        falloff: p.float("_TerrainLayer_BlendFalloff"),
        by_direction: p.flag("_TerrainLayer_BlendDetail"),
        direction: [x, y, z],
        mask: mask
            .then(|| p.texture("_TerrainLayer_BlendMask", Role::Color))
            .flatten()
            .map(|t| t.image),
        mask_st: p.st("_TerrainLayer_BlendMask"),
        mask_uv1: mask && p.float("_TerrainLayer_BlendMaskUVSet") > 0.5,
        mask_invert: mask && p.flag("_TerrainLayer_BlendMaskInvert"),
    })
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
    p.float(name).clamp(0.0, 3.0) as u8 // as-ok: render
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
