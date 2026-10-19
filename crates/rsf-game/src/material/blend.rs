//! Layered Rust shaders: Blend 4-Way (three layers on vertex R/G/B), Blend Layer (one layer from
//! the `_Detail*` slots on a vertex channel) and Terrain Blend (base + detail; the terrain meld
//! needs the terrain and is left to the custom pipeline).

use super::props::Props;
use super::standard::{base, detail};
use super::surface::{Channel, Family, Layer, Surface, Tex};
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
        let spec = LayerSlots {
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
        if p.peek_float(&k("AlbedoTintMask")) == 0.0 {
            p.mark(&[&k("AlbedoTintMask")]);
        }
        if let Some(layer) = layer(p, &spec, channel) {
            s.layers.push(layer);
        }
    }
    s.detail = detail(p);
    s
}

pub fn blend_layer(p: &mut Props<'_, '_, '_>, specular_setup: bool) -> Surface {
    let mut s = base(p, Family::BlendLayer, specular_setup);
    if p.keyword("_DETAILBLENDLAYER_ON") {
        let channel = if p.float("_DetailBlendMaskVertexSource") > 0.5 {
            Channel::R
        } else {
            Channel::A
        };
        let gloss_map = p.keyword("_DETAIL_METALLICGLOSSMAP");
        let spec = LayerSlots {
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
        s.layers.extend(layer(p, &spec, channel));
    } else {
        p.mark_inert_prefix("_Detail");
        p.mark(&["_UVSec", "_DETAIL_METALLICGLOSSMAP", "_DETAIL_SPECGLOSSMAP"]);
    }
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

/// UV0/UV1 only (meshes carry two UV sets here); another set leaves the layer unmapped.
fn uv1(p: &mut Props<'_, '_, '_>, name: &str) -> Option<bool> {
    match p.peek_float(name) as i32 {
        0 => Some(false),
        1 => {
            p.mark(&[name]);
            Some(true)
        }
        _ => None,
    }
}

fn layer(p: &mut Props<'_, '_, '_>, n: &LayerSlots, channel: Channel) -> Option<Layer> {
    let uv = uv1(p, &n.uv_set)?;
    let mask_uv = uv1(p, &n.mask_uv_set)?;
    if mask_uv != uv {
        return None;
    }
    let metal_gloss: Option<Tex> = n
        .metal_gloss
        .as_deref()
        .and_then(|name| p.texture(name, Role::Color));
    Some(Layer {
        albedo: p.texture(&n.albedo, Role::Color),
        color: p.color(&n.color),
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
        uv1: uv,
    })
}
