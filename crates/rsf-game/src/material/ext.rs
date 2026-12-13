//! Fills [`RustSurface`] (uniform + textures) from a [`Surface`]. Flag bits mirror
//! `assets/shaders/rust_surface_bindings.wesl`.

use super::gpu::{Img, RustSurface, RustSurfaceUniform};
use super::standard::srgb_to_linear;
use super::surface::{
    Alpha, BackNormal, Channel, Detail, Family, Surface, TerrainLayer, TerrainSource, Tex,
    VertexApply, Workflow,
};
use bevy::math::Vec4;

pub(crate) mod flag {
    pub const NORMAL_MAP: u32 = 1;
    pub const MASK_MAP: u32 = 1 << 1;
    pub const SPECULAR: u32 = 1 << 2;
    pub const OCCLUSION_MAP: u32 = 1 << 3;
    pub const OCCLUSION_UV1: u32 = 1 << 4;
    pub const DETAIL: u32 = 1 << 5;
    pub const DETAIL_ALBEDO: u32 = 1 << 6;
    pub const DETAIL_NORMAL: u32 = 1 << 7;
    pub const DETAIL_MASK: u32 = 1 << 8;
    pub const DETAIL_LERP: u32 = 1 << 9;
    pub const DETAIL_UV1: u32 = 1 << 10;
    pub const DETAIL_MASK_UV: u32 = 1 << 11;
    pub const DETAIL_OCCLUSION: u32 = 1 << 12;
    pub const PREMULTIPLY: u32 = 1 << 13;
    pub const EMISSION: u32 = 1 << 14;
    pub const EMISSION_MAP: u32 = 1 << 15;
    /// Shifted left by the layer index (0..3).
    pub const LAYER_ALBEDO: u32 = 1 << 16;
    pub const LAYER_NORMAL: u32 = 1 << 19;
    pub const LAYER_MASK: u32 = 1 << 22;
    pub const LAYER_HEIGHT: u32 = 1 << 25;
    pub const EMISSION_MASK: u32 = 1 << 28;
    pub const EMISSION_UV1: u32 = 1 << 29;
    pub const EMISSION_FRESNEL: u32 = 1 << 30;
    pub const EMISSION_FRESNEL_INVERT: u32 = 1 << 31;
    /// `flags2` bits.
    pub const FOLIAGE: u32 = 1;
    pub const TRANSLUCENCY_MAP: u32 = 1 << 1;
    pub const BACK_FLIP: u32 = 1 << 2;
    pub const BACK_FLIP_Z: u32 = 1 << 3;
    pub const DETAIL_AFTER_LAYERS: u32 = 1 << 4;
    /// The secondary detail's bits sit in `flags2` at the primary's values (DETAIL..=DETAIL_OCCLUSION).
    pub const TERRAIN_LAYER: u32 = 1 << 13;
    pub const TERRAIN_MASK_INVERT: u32 = 1 << 14;
    pub const DETAIL_OCCLUSION_ALPHA: u32 = 1 << 15;
    pub const DETAIL2_OCCLUSION_ALPHA: u32 = 1 << 16;
    /// Terrain Blend `_UVSec` 1: both details' normals are in UV1's tangent frame.
    pub const DETAIL_UV1_FRAME: u32 = 1 << 17;
    /// The translated vanilla pass draws this material's G-buffer (`crate::mat_xlate`); ours skips it.
    pub const XLATE_DRAWN: u32 = 1 << 18;
    /// The translated vanilla forward pass draws this material; ours skips every colour pass.
    pub const XLATE_FORWARD_DRAWN: u32 = 1 << 19;
}

fn linear([r, g, b, a]: [f32; 4]) -> Vec4 {
    Vec4::new(srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b), a)
}

fn st(t: Option<Tex>) -> Vec4 {
    Vec4::from_array(t.map_or([1.0, 1.0, 0.0, 0.0], |t| t.st))
}

fn vertex_mode(v: VertexApply) -> (u32, f32) {
    match v {
        VertexApply::Off => (0, 0.0),
        VertexApply::Albedo(s) => (1, s),
        VertexApply::Occlusion(s) => (2, s),
    }
}

fn bits(pairs: &[(bool, u32)]) -> u32 {
    pairs
        .iter()
        .filter(|(on, _)| *on)
        .fold(0, |acc, (_, b)| acc | b)
}

pub fn melds_terrain(u: &RustSurfaceUniform) -> bool {
    u.flags2 & flag::TERRAIN_LAYER != 0
}

fn detail_bits(d: &Detail) -> u32 {
    flag::DETAIL
        | bits(&[
            (d.albedo.is_some(), flag::DETAIL_ALBEDO),
            (d.normal.is_some(), flag::DETAIL_NORMAL),
            (d.mask.is_some(), flag::DETAIL_MASK),
            (d.lerp, flag::DETAIL_LERP),
            (d.uv1, flag::DETAIL_UV1),
            (d.occlusion.is_some(), flag::DETAIL_OCCLUSION),
        ])
}

fn detail_params(d: &Detail) -> Vec4 {
    Vec4::new(
        d.normal_scale,
        d.overlay_metallic,
        d.overlay_smoothness,
        d.occlusion_strength,
    )
}

fn terrain_layer(u: &mut RustSurfaceUniform, t: &TerrainLayer) {
    let source = match t.source {
        TerrainSource::Height => 0.0,
        TerrainSource::VertexAlpha => 1.0,
        TerrainSource::VertexRed => 2.0,
        TerrainSource::Mask => 3.0,
    };
    u.flags2 |= flag::TERRAIN_LAYER | bits(&[(t.mask_invert, flag::TERRAIN_MASK_INVERT)]);
    let by_direction = if t.by_direction { 1.0 } else { 0.0 };
    u.terrain_layer = Vec4::new(t.factor + 1.0, t.falloff, by_direction, source);
    let [x, y, z] = t.direction;
    u.terrain_dir = Vec4::new(x, y, z, if t.mask_uv1 { 1.0 } else { 0.0 });
    u.terrain_mask_st = Vec4::from_array(t.mask_st);
}

pub fn extension(s: &Surface, img: &dyn Fn(Option<usize>) -> Img) -> RustSurface {
    let tex = |t: Option<Tex>| img(t.map(|t| t.image));
    let mut u = RustSurfaceUniform {
        flags: bits(&[
            (s.normal.is_some(), flag::NORMAL_MAP),
            (s.mask.is_some(), flag::MASK_MAP),
            (s.occlusion.is_some(), flag::OCCLUSION_MAP),
            (s.occlusion_uv1, flag::OCCLUSION_UV1),
            (s.alpha == Alpha::Premultiplied, flag::PREMULTIPLY),
            (s.emission.is_some(), flag::EMISSION),
            (s.emission_map.is_some(), flag::EMISSION_MAP),
            (s.emission_mask.is_some(), flag::EMISSION_MASK),
            (s.emission_uv1, flag::EMISSION_UV1),
            (s.emission_fresnel.is_some(), flag::EMISSION_FRESNEL),
            (
                s.emission_fresnel.is_some_and(|(_, inv)| inv),
                flag::EMISSION_FRESNEL_INVERT,
            ),
        ]),
        normal_scale: s.normal_scale,
        occlusion_strength: s.occlusion_strength,
        ..Default::default()
    };
    match s.workflow {
        Workflow::Metallic {
            metallic,
            smoothness,
        } => (u.metallic, u.smoothness) = (metallic, smoothness),
        Workflow::Specular { color, smoothness } => {
            u.flags |= flag::SPECULAR;
            u.spec_color = linear([color[0], color[1], color[2], 1.0]);
            u.smoothness = smoothness;
        }
    }
    let (vcm, vcs) = vertex_mode(s.vertex_color);
    let (vam, vas) = vertex_mode(s.vertex_alpha);
    (u.vertex_color_mode, u.vertex_alpha_mode) = (vcm, vam);
    u.misc = Vec4::new(vcs, vas, s.env_occlusion, s.horizon_fade);
    let [er, eg, eb] = s.emission.unwrap_or([0.0; 3]);
    let fresnel_power = s.emission_fresnel.map_or(1.0, |(p, _)| p);
    u.emission = Vec4::new(er, eg, eb, fresnel_power);
    u.emission_st = st(s.emission_map);
    u.emission_mask_st = st(s.emission_mask);
    let mut ext = RustSurface {
        normal_map: img(s.normal),
        mask_map: img(s.mask),
        occlusion_map: img(s.occlusion),
        emission_map: tex(s.emission_map),
        emission_mask: tex(s.emission_mask),
        ..Default::default()
    };
    u.flags2 = bits(&[
        (s.back_normal == BackNormal::Flip, flag::BACK_FLIP),
        (s.back_normal == BackNormal::FlipZ, flag::BACK_FLIP_Z),
    ]);
    if let Some(d) = &s.detail {
        u.flags |= detail_bits(d);
        u.flags2 |= bits(&[
            (d.occlusion_alpha, flag::DETAIL_OCCLUSION_ALPHA),
            (
                s.family == Family::TerrainBlend && d.uv1,
                flag::DETAIL_UV1_FRAME,
            ),
        ]);
        u.detail_color = linear(d.color);
        u.detail_st = Vec4::from_array(d.st);
        u.detail_params = detail_params(d);
        u.detail_blend_flags = d.blend_flags;
        u.detail_weight = Vec4::new(1.0, 1.0, 0.0, 0.0);
        ext.detail_albedo = tex(d.albedo);
        ext.detail_normal = tex(d.normal);
        ext.detail_mask = img(d.mask);
        ext.detail_occlusion = img(d.occlusion);
    }
    if let Some(d) = &s.detail2 {
        u.flags2 |= detail_bits(d) | bits(&[(d.occlusion_alpha, flag::DETAIL2_OCCLUSION_ALPHA)]);
        u.detail2_color = linear(d.color);
        u.detail2_st = Vec4::from_array(d.st);
        u.detail2_params = detail_params(d);
        u.detail2_blend_flags = d.blend_flags;
        ext.detail2_albedo = tex(d.albedo);
        ext.detail2_normal = tex(d.normal);
        ext.detail2_mask = img(d.mask);
    }
    if let Some(t) = &s.terrain_layer {
        terrain_layer(&mut u, t);
        ext.terrain_mask = img(t.mask);
    }
    if let Some(w) = s.detail.as_ref().and_then(|d| d.four_way) {
        u.flags |= flag::DETAIL_MASK_UV;
        u.flags2 |= bits(&[(w.after_layers, flag::DETAIL_AFTER_LAYERS)]);
        u.detail_weight = Vec4::new(w.factor + 1.0, w.falloff, 0.0, 0.0);
        u.detail_mask_st = Vec4::from_array(w.mask_st);
    }
    if let Some(f) = &s.foliage {
        u.flags2 |= flag::FOLIAGE | bits(&[(f.map.is_some(), flag::TRANSLUCENCY_MAP)]);
        let [r, g, b] = f.translucency;
        u.translucency = Vec4::new(r, g, b, f.transmission_scale);
        ext.translucency_map = img(f.map);
    }
    u.layer_count = s.layers.len().min(3) as u32;
    let mut slots = [
        [
            &mut ext.layer_albedo_0,
            &mut ext.layer_normal_0,
            &mut ext.layer_mask_0,
            &mut ext.layer_height_0,
        ],
        [
            &mut ext.layer_albedo_1,
            &mut ext.layer_normal_1,
            &mut ext.layer_mask_1,
            &mut ext.layer_height_1,
        ],
        [
            &mut ext.layer_albedo_2,
            &mut ext.layer_normal_2,
            &mut ext.layer_mask_2,
            &mut ext.layer_height_2,
        ],
    ];
    for (i, (l, slot)) in s.layers.iter().zip(slots.iter_mut()).enumerate() {
        let maps = [l.albedo, l.normal, l.metal_gloss, l.height];
        let layer_bits = [
            flag::LAYER_ALBEDO,
            flag::LAYER_NORMAL,
            flag::LAYER_MASK,
            flag::LAYER_HEIGHT,
        ];
        for ((map, bit), out) in maps.iter().zip(layer_bits).zip(slot.iter_mut()) {
            if map.is_some() {
                u.flags |= bit << i;
            }
            **out = tex(*map);
        }
        let [r, g, b, _] = l.color;
        u.layer_color[i] = linear([r, g, b, l.weight_scale]);
        u.layer_st[i] = Vec4::from_array(l.st);
        u.layer_height_st[i] = st(l.height);
        u.layer_params[i] = Vec4::new(l.metallic, l.smoothness, l.normal_scale, l.factor);
        let channel = match l.channel {
            Channel::R => 0.0,
            Channel::G => 1.0,
            Channel::B => 2.0,
            Channel::A => 3.0,
        };
        let flag = |b: bool| if b { 1.0 } else { 0.0 };
        u.layer_params2[i] = Vec4::new(l.falloff, flag(l.invert), channel, l.uv_set as f32);
        u.layer_params3[i] = Vec4::new(
            flag(l.tint_mask),
            l.mask_uv_set as f32,
            flag(l.add_low_freq),
            l.occlusion_override,
        );
    }
    ext.params = u;
    ext
}

#[cfg(test)]
#[path = "ext_tests.rs"]
mod tests;
