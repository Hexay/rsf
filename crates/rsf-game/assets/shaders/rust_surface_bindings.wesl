// Uniform, textures and sampling helpers of rsf-game's RustSurface material extension (our own
// code). Layout and flag bits must match src/material/gpu.rs.

import bevy_pbr::render::{pbr_bindings, mesh_view_bindings::view};

struct RustSurface {
    flags: u32,
    layer_count: u32,
    vertex_color_mode: u32,
    vertex_alpha_mode: u32,
    metallic: f32,
    smoothness: f32,
    normal_scale: f32,
    occlusion_strength: f32,
    spec_color: vec4<f32>,
    // x vertex colour strength, y vertex alpha strength, z env. occlusion, w horizon fade
    misc: vec4<f32>,
    // rgb linear HDR colour, w fresnel power
    emission: vec4<f32>,
    emission_st: vec4<f32>,
    emission_mask_st: vec4<f32>,
    detail_color: vec4<f32>,
    // `_DetailAlbedoMap_ST`, bound or not
    detail_st: vec4<f32>,
    // x normal scale, y overlay metallic, z overlay smoothness, w occlusion strength
    detail_params: vec4<f32>,
    // weight min(|mask * x| ^ y, 1): x Blend 4-Way's factor + 1, y its falloff (else 1, 1)
    detail_weight: vec4<f32>,
    // Blend 4-Way: `_DetailMask_ST` on the detail UV set (DETAIL_MASK_UV)
    detail_mask_st: vec4<f32>,
    // rgb linear tint, w scale on the vertex channel (Blend Layer: tint alpha; 4-way: 1)
    layer_color: array<vec4<f32>, 3>,
    // the layer albedo slot's `_ST`, bound or not; normal and metal-gloss maps share it
    layer_st: array<vec4<f32>, 3>,
    layer_height_st: array<vec4<f32>, 3>,
    // x metallic, y smoothness, z normal scale, w blend factor
    layer_params: array<vec4<f32>, 3>,
    // x falloff, y invert height, z vertex channel (0 r, 1 g, 2 b, 3 a), w UV set (0-3)
    layer_params2: array<vec4<f32>, 3>,
    // x albedo tint mask, y height-mask UV set (0-3), z add low-frequency mask, w base occlusion override
    layer_params3: array<vec4<f32>, 3>,
    // Core/Foliage `_Translucency` (linear rgb), w Bevy diffuse transmission per unit of it
    translucency: vec4<f32>,
    // Terrain Blend's secondary detail, as detail_color / detail_st / detail_params
    detail2_color: vec4<f32>,
    detail2_st: vec4<f32>,
    detail2_params: vec4<f32>,
    // x factor + 1, y falloff, z by direction, w source (0 none, 1 vertex A, 2 vertex R, 3 mask)
    terrain_layer: vec4<f32>,
    // xyz Unity world direction, w mask UV set
    terrain_dir: vec4<f32>,
    terrain_mask_st: vec4<f32>,
    // LERP detail terms: 1 albedo, 2 normal, 4 occlusion, 8 metallic, 16 smoothness
    detail_blend_flags: u32,
    flags2: u32,
    detail2_blend_flags: u32,
}

const NORMAL_MAP: u32 = 1u;
const MASK_MAP: u32 = 2u;
const SPECULAR: u32 = 4u;
const OCCLUSION_MAP: u32 = 8u;
const OCCLUSION_UV1: u32 = 16u;
const DETAIL: u32 = 32u;
const DETAIL_ALBEDO: u32 = 64u;
const DETAIL_NORMAL: u32 = 128u;
const DETAIL_MASK: u32 = 256u;
const DETAIL_LERP: u32 = 512u;
const DETAIL_UV1: u32 = 1024u;
const DETAIL_MASK_UV: u32 = 2048u;
const DETAIL_OCCLUSION: u32 = 4096u;
const PREMULTIPLY: u32 = 8192u;
const EMISSION: u32 = 16384u;
const EMISSION_MAP: u32 = 32768u;
const LAYER_ALBEDO: u32 = 65536u;   // << layer
const LAYER_NORMAL: u32 = 524288u;  // << layer
const LAYER_MASK: u32 = 4194304u;   // << layer
const LAYER_HEIGHT: u32 = 33554432u; // << layer
const EMISSION_MASK: u32 = 268435456u;
const EMISSION_UV1: u32 = 536870912u;
const EMISSION_FRESNEL: u32 = 1073741824u;
const EMISSION_FRESNEL_INVERT: u32 = 2147483648u;
// flags2
const FOLIAGE: u32 = 1u;
const TRANSLUCENCY_MAP: u32 = 2u;
const BACK_FLIP: u32 = 4u;
const BACK_FLIP_Z: u32 = 8u;
const DETAIL_AFTER_LAYERS: u32 = 16u;
// flags2 also holds the secondary detail's DETAIL..DETAIL_OCCLUSION bits at the primary's values.
const TERRAIN_LAYER: u32 = 8192u;
const TERRAIN_MASK_INVERT: u32 = 16384u;
const DETAIL_OCCLUSION_ALPHA: u32 = 32768u;
const DETAIL2_OCCLUSION_ALPHA: u32 = 65536u;
const DETAIL_UV1_FRAME: u32 = 131072u;
const XLATE_DRAWN: u32 = 262144u;
const XLATE_FORWARD_DRAWN: u32 = 524288u;

// Unity's built-in "grey" (8-bit 128, sRGB) sampled in linear space, and Unity's
// unity_ColorSpaceDouble.
const GREY_LINEAR: f32 = 0.21586050;
const COLOR_SPACE_DOUBLE: f32 = 4.59479380;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> rs: RustSurface;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var normal_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var mask_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var occlusion_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var detail_albedo: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var detail_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var detail_mask: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var translucency_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var detail_occlusion: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(109) var layer_albedo_0: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(110) var layer_albedo_1: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(111) var layer_albedo_2: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(112) var layer_normal_0: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(113) var layer_normal_1: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(114) var layer_normal_2: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(115) var layer_mask_0: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(116) var layer_mask_1: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(117) var layer_mask_2: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(118) var layer_height_0: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(119) var layer_height_1: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(120) var layer_height_2: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(121) var emission_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(122) var emission_mask: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(123) var detail2_albedo: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(124) var detail2_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(125) var detail2_mask: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(126) var terrain_mask: texture_2d<f32>;

fn has(bit: u32) -> bool {
    return (rs.flags & bit) != 0u;
}

fn has2(bit: u32) -> bool {
    return (rs.flags2 & bit) != 0u;
}

// Every map shares the albedo's sampler (Unity's repeat/aniso settings for the main texture).
fn smp(t: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> {
    return textureSampleBias(t, pbr_bindings::base_color_sampler, uv, view.mip_bias);
}

fn tiled(uv: vec2<f32>, st: vec4<f32>) -> vec2<f32> {
    return uv * st.xy + st.zw;
}

// RG8 normal (Unity's x = r * a, y = g, unpacked at upload) with UnpackScaleNormal's scale.
fn unpack_normal(s: vec4<f32>, scale: f32) -> vec3<f32> {
    let xy = (s.rg * 2.0 - 1.0) * scale;
    return vec3(xy, sqrt(saturate(1.0 - dot(xy, xy))));
}

fn blend_normals(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return normalize(vec3(a.xy + b.xy, a.z * b.z));
}

// kind: 0 albedo, 1 normal, 2 metallic-gloss, 3 height. Uniform control flow (layer is uniform).
fn layer_sample(kind: u32, layer: u32, uv: vec2<f32>) -> vec4<f32> {
    switch kind * 3u + layer {
        case 0u: { return smp(layer_albedo_0, uv); }
        case 1u: { return smp(layer_albedo_1, uv); }
        case 2u: { return smp(layer_albedo_2, uv); }
        case 3u: { return smp(layer_normal_0, uv); }
        case 4u: { return smp(layer_normal_1, uv); }
        case 5u: { return smp(layer_normal_2, uv); }
        case 6u: { return smp(layer_mask_0, uv); }
        case 7u: { return smp(layer_mask_1, uv); }
        case 8u: { return smp(layer_mask_2, uv); }
        case 9u: { return smp(layer_height_0, uv); }
        case 10u: { return smp(layer_height_1, uv); }
        default: { return smp(layer_height_2, uv); }
    }
}
