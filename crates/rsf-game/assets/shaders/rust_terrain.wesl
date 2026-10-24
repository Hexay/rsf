// rsf-game terrain (our own code, written from the client's TerrainConfig and terrain material
// data and the disassembly of Rust/Standard Terrain's G-buffer pass, checked against it by
// `shader-oracle reference`). Extends bevy_pbr's StandardMaterial, whose base texture is the
// alpha (holes) map. Rust side: src/terrain/material.rs.
//
// Array packing: albedo rgb + normal x in a; normal array r gloss, g height, b occlusion,
// a normal y (both BC3 sRGB; alpha stays linear). Control weights are divided by their L2
// norm. Layer UVs are metres from the terrain's corner / tiling, and each array is sampled at
// uv and uv * UVMIX multiplier, mixed by saturate((eye distance - start) / distance). Layers
// composite in order onto the fallback: hm = min(((factor + 1) * w * h)^falloff, 1). Per layer,
// tint = biome-weighted colour, and an overlay coat (biome-weighted colour/params) covers low
// areas: m = min(((1 - h) * strength * (blend + 1))^falloff, 1), taking F0 to 0.04. The normal
// is the layer normal in the frame of the map's normal texture (`Terrain_Normal`).

// In the deferred prepass (PREPASS_PIPELINE, the RRP path) it writes Rust's G-buffer instead,
// standard layout (src/rrp/).

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
};
import bevy_pbr::render::mesh_view_bindings::view;
@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{VertexOutput, FragmentOutput};
@else
import bevy_pbr::render::forward_io::{VertexOutput, FragmentOutput};
import rsf_game::rrp_gbuffer::{GBuffer, pack_gbuffer, rt2_standard};

struct TerrainUniform {
    // x 1/tiling, y blend factor, z blend falloff, w smoothness multiplier
    layer: array<vec4<f32>, 8>,
    // x UV-mix multiplier, y start (m), z 1/distance, w metallic
    uvmix: array<vec4<f32>, 8>,
    // x F0 (SpecularReflectivity * 0.08)
    f0: array<vec4<f32>, 8>,
    tint: array<vec4<f32>, 40>,
    overlay: array<vec4<f32>, 40>,
    // x smoothness, y normal intensity, z blend factor, w blend falloff
    overlay_params: array<vec4<f32>, 40>,
    // rgb albedo, a smoothness
    fallback: vec4<f32>,
    // x arrays bound, y slices, z half the map size, w fallback metallic
    misc: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> tu: TerrainUniform;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var control0: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var map_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var control1: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var biome_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var albedo_array: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var array_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var normal_array: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var normal_tex: texture_2d<f32>;

struct Layer {
    albedo: vec3<f32>,
    // tangent-space normal xy in 0..1
    normal: vec2<f32>,
    gloss: f32,
    occlusion: f32,
    height: f32,
    f0: f32,
}

fn blend_pow(x: f32, falloff: f32) -> f32 {
    return min(pow(max(x, 0.0), falloff), 1.0);
}

// Biome weights: arid, temperate, tundra, arctic from the biome map; jungle is the rest.
struct Biomes {
    w: vec4<f32>,
    jungle: f32,
}

fn entry(table: u32, k: u32) -> vec4<f32> {
    if table == 0u {
        return tu.tint[k];
    }
    if table == 1u {
        return tu.overlay[k];
    }
    return tu.overlay_params[k];
}

fn biome_mix(table: u32, layer: u32, b: Biomes) -> vec4<f32> {
    let k = layer * 5u;
    return entry(table, k) * b.w.x + entry(table, k + 1u) * b.w.y + entry(table, k + 2u) * b.w.z
        + entry(table, k + 3u) * b.w.w + entry(table, k + 4u) * b.jungle;
}

struct Footprint {
    // metres from the terrain's corner, and their screen derivatives
    xz: vec2<f32>,
    dx: vec2<f32>,
    dy: vec2<f32>,
    eye_distance: f32,
}

fn sample_array(arr: texture_2d_array<f32>, i: u32, f: Footprint, s: f32) -> vec4<f32> {
    let m = tu.uvmix[i];
    let near = textureSampleGrad(arr, array_sampler, f.xz * s, i, f.dx * s, f.dy * s);
    let s2 = s * m.x;
    let far = textureSampleGrad(arr, array_sampler, f.xz * s2, i, f.dx * s2, f.dy * s2);
    return mix(near, far, saturate((f.eye_distance - m.y) * m.z));
}

fn sample_layer(i: u32, f: Footprint, b: Biomes) -> Layer {
    var l: Layer;
    let tint = biome_mix(0u, i, b).rgb;
    l.f0 = tu.f0[i].x;
    if tu.misc.x < 0.5 {
        l.albedo = tint * 0.25;
        l.normal = vec2(0.5);
        l.gloss = 0.0;
        l.occlusion = 1.0;
        l.height = 0.5;
        return l;
    }
    let s = tu.layer[i].x;
    let a = sample_array(albedo_array, i, f, s);
    let n = sample_array(normal_array, i, f, s);
    l.albedo = tint * a.rgb;
    l.normal = vec2(a.a, n.a);
    l.gloss = n.r * tu.layer[i].w;
    l.occlusion = n.b;
    l.height = n.g;
    let oc = biome_mix(1u, i, b);
    let op = biome_mix(2u, i, b);
    let m = blend_pow((1.0 - l.height) * oc.a * (op.z + 1.0), op.w);
    l.albedo = mix(l.albedo, oc.rgb, m);
    l.gloss = mix(l.gloss, op.x, m);
    l.normal = mix(l.normal, (l.normal - 0.5) * op.y + 0.5, m);
    l.f0 = mix(l.f0, 0.04, m);
    return l;
}

// Unity-space normal: the layer's tangent-space xy in the frame of the map normal `n`
// (tangent (n.y, -n.x, 0), bitangent (-n.x n.z, -n.y n.z, n.x² + n.y²), unnormalised as vanilla).
fn terrain_normal(n: vec3<f32>, nxy: vec2<f32>) -> vec3<f32> {
    let xy = nxy * 2.0 - 1.0;
    let z = sqrt(1.0 - min(dot(xy, xy), 1.0));
    let t = vec3(n.y, -n.x, 0.0);
    let bt = vec3(-n.x * n.z, -n.y * n.z, n.x * n.x + n.y * n.y);
    return normalize(t * xy.x + bt * xy.y + n * z);
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let c0 = textureSample(control0, map_sampler, in.uv);
    let c1 = textureSample(control1, map_sampler, in.uv);
    let norm = sqrt(dot(c0, c0) + dot(c1, c1));
    let inv = select(1.0, 1.0 / norm, norm > 1e-5);
    var w = array<f32, 8>(c0.r, c0.g, c0.b, c0.a, c1.r, c1.g, c1.b, c1.a);
    let bt = textureSample(biome_map, map_sampler, in.uv);
    let b = Biomes(bt, max(1.0 - dot(bt, vec4(1.0)), 0.0));
    let nt = textureSample(normal_tex, map_sampler, in.uv);
    let nx = nt.a * 2.0 - 1.0;
    let nz = nt.g * 2.0 - 1.0;
    let n_map = vec3(nx, sqrt(1.0 - min(nx * nx + nz * nz, 1.0)), nz);

    // Unity world xz (Bevy z mirrored); derivatives taken in uniform control flow.
    var f: Footprint;
    f.xz = vec2(in.world_position.x, -in.world_position.z) + tu.misc.z;
    f.dx = dpdx(f.xz);
    f.dy = dpdy(f.xz);
    f.eye_distance = distance(view.world_position, in.world_position.xyz);

    var albedo = tu.fallback.rgb;
    var nxy = vec2(0.5);
    var gloss = tu.fallback.a;
    var occlusion = 1.0;
    var metallic = tu.misc.w;
    var f0 = 0.04;
    for (var i = 0u; i < 8u; i++) {
        let wi = w[i] * inv;
        if wi < 0.01 {
            continue;
        }
        let l = sample_layer(i, f, b);
        let hm = blend_pow((tu.layer[i].y + 1.0) * wi * l.height, tu.layer[i].z);
        albedo = mix(albedo, l.albedo, hm);
        nxy = mix(nxy, l.normal, hm);
        gloss = mix(gloss, l.gloss, hm);
        occlusion = mix(occlusion, l.occlusion, hm);
        metallic = mix(metallic, tu.uvmix[i].w, hm);
        f0 = mix(f0, l.f0, hm);
    }

    let n_unity = terrain_normal(n_map, nxy);
    pbr_input.N = n_unity * vec3(1.0, 1.0, -1.0);

    pbr_input.material.base_color = vec4(albedo, pbr_input.material.base_color.a);
    pbr_input.material.metallic = metallic;
    pbr_input.material.perceptual_roughness = 1.0 - saturate(gloss);
    pbr_input.diffuse_occlusion *= occlusion;
    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color,
    );
    var out: FragmentOutput;
    @if(PREPASS_PIPELINE) {
        var g: GBuffer;
        g.f0 = mix(vec3(f0), albedo, metallic);
        // Unity's energy conservation: diffuse loses the brightest F0 channel.
        let spec_max = max(g.f0.r, max(g.f0.g, g.f0.b));
        g.diffuse = albedo * (1.0 - metallic) * (1.0 - spec_max);
        g.occlusion = occlusion;
        g.smoothness = saturate(gloss);
        g.rt2 = rt2_standard(n_unity);
        g.emission = vec3(0.0);
        out.deferred = pack_gbuffer(g);
        out.deferred_lighting_pass_id = 1u;
    }
    @if(!PREPASS_PIPELINE) {
        out.color = apply_pbr_lighting(pbr_input);
        out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    }
    return out;
}
