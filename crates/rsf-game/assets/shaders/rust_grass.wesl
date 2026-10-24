// rsf-game grass and splat rocks (our own code, written from the client's FoliagePlacement
// kernel and Core/Foliage disassembly). Rust side: src/grass/render/. Instances carry a Unity
// pivot frame; geometry is built in Unity space and mirrored to Bevy (z -> -z) at the end.
//
// Distance fade (kernel): fade = smoothstep over [full, far] of the camera distance; a cell's
// density becomes density * fade, an instance survives while rand < density * fade and its
// index < max(floor(density * fade), 1), and shrinks by saturate((fade - r) / (1 - r)),
// r = rand / (density * fade). Horizontal axes also scale by 1 + saturate(d / far) * (ds - 1).

//
// RRP_DEFERRED (src/grass/render/deferred.rs): the same instances into the RRP G-buffer, under
// bevy's prepass view bind group (view at 0, globals at 1).

import bevy_pbr::render::{
    mesh_view_bindings::{view, globals},
    pbr_types::{pbr_input_new, STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT},
    pbr_functions::{apply_pbr_lighting, calculate_view, main_pass_post_lighting_processing},
    mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
    view_transformations::position_world_to_clip,
};
import bevy_render::globals::Globals;
import rsf_game::rrp_gbuffer::{GBuffer, pack_gbuffer, rt2_standard, rt2_foliage};

@if(RRP_DEFERRED)
@group(0) @binding(1) var<uniform> prepass_globals: Globals;

@if(RRP_DEFERRED)
fn time() -> f32 {
    return prepass_globals.time;
}

@if(!RRP_DEFERRED)
fn time() -> f32 {
    return globals.time;
}

struct GrassParams {
    // x clip, y normal scale, z roughness (foliage) / gloss (standard), w specular / metallic
    surface: vec4<f32>,
    // x occlusion strength, y edge contrast, z translucency, w kind (0 foliage, 1 standard)
    shading: vec4<f32>,
    // x height-bend amplitude, y height-bend frequency, z flutter frequency, w branch amplitude
    wind: vec4<f32>,
    // x fade distance, y full-density distance, z normal map bound, w two-sided
    misc: vec4<f32>,
}

@group(2) @binding(0) var<uniform> params: GrassParams;
@group(2) @binding(1) var albedo_map: texture_2d<f32>;
@group(2) @binding(2) var normal_map: texture_2d<f32>;
@group(2) @binding(3) var extra_map: texture_2d<f32>;
@group(2) @binding(4) var map_sampler: sampler;

const TAU: f32 = 6.2831853;
const WIND_STRENGTH: f32 = 0.15;
const WIND_DIR: vec3<f32> = vec3<f32>(0.928, 0.0, 0.371);

struct Vertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @if(VERTEX_TANGENTS) @location(4) tangent: vec4<f32>,
    @if(VERTEX_COLORS) @location(5) color: vec4<f32>,
    // pivot (Bevy), yaw
    @location(8) i0: vec4<f32>,
    // Unity normal x/z, scale, rand
    @location(9) i1: vec4<f32>,
    // density, index, distance scaling
    @location(10) i2: vec3<f32>,
    @location(11) tint: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) world_tangent: vec4<f32>,
    // rgb tint, a vertex occlusion
    @location(4) tint: vec4<f32>,
    @location(5) edge: f32,
}

fn mirror(v: vec3<f32>) -> vec3<f32> {
    return vec3(v.x, v.y, -v.z);
}

fn smooth_wave(x: f32) -> f32 {
    let t = abs(fract(x + 0.5) * 2.0 - 1.0);
    return t * t * (3.0 - 2.0 * t);
}

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let pivot = v.i0.xyz;
    let far = params.misc.x;
    let d = distance(view.world_position.xyz, pivot);
    let s = saturate((d - far) / (params.misc.y - far));
    let fade = s * s * (3.0 - 2.0 * s);
    let dens = v.i2.x * fade;
    if v.i1.w >= dens || v.i2.y >= max(floor(dens), 1.0) {
        out.position = vec4(2.0, 2.0, 2.0, 1.0);
        return out;
    }
    let r = v.i1.w / dens;
    let sv = v.i1.z * saturate((fade - r) / (1.0 - r));
    let sh = sv * (1.0 + saturate(d / far) * (v.i2.z - 1.0));

    let up = normalize(vec3(v.i1.x, 1.0, v.i1.y));
    let a = v.i0.w * TAU;
    let ax = normalize(cross(up, vec3(-cos(a), 0.0, sin(a))));
    let az = cross(ax, up);
    let pu = mirror(pivot);
    let lu = mirror(v.position);
    var wu = ax * (lu.x * sh) + up * (lu.y * sv) + az * (lu.z * sh) + pu;

    let phase = fract(sin(dot(pu.xz, vec2(12.9898, 78.233))) * 43758.5453);
    let h = max(lu.y, 0.0) * sv;
    let t = time();
    let sway = smooth_wave(t * params.wind.y + phase) * 2.0 - 1.0 + 0.5 * smooth_wave(t * 0.37 + phase * 3.1);
    let flutter = smooth_wave(t * params.wind.z * 4.0 + dot(lu, vec3(3.1, 1.7, 2.3))) - 0.5;
    wu += WIND_DIR * (sway * params.wind.x * WIND_STRENGTH * h * h + flutter * params.wind.w * 0.03 * h);

    let nu = normalize(ax * (v.normal.x * sh) + up * (v.normal.y * sv) - az * (v.normal.z * sh));
    let wb = mirror(wu);
    out.world_position = vec4(wb, 1.0);
    out.position = position_world_to_clip(wb);
    out.world_normal = mirror(nu);
    out.uv = v.uv;
    out.tint = vec4(v.tint.rgb, 1.0);
    @if(VERTEX_COLORS) {
        out.tint.a = v.color.a;
    }
    @if(VERTEX_TANGENTS) {
        let tu = ax * v.tangent.x + up * v.tangent.y - az * v.tangent.z;
        out.world_tangent = vec4(mirror(normalize(tu)), v.tangent.w);
    }
    let vdir = normalize(view.world_position.xyz - wb);
    let c = params.shading.y;
    out.edge = saturate(abs(dot(vdir, out.world_normal)) * 1.5 * (1.0 + 2.0 * c) - c) * 0.75 + 0.25;
    return out;
}

struct GrassSurf {
    base: vec4<f32>,
    extra: vec4<f32>,
    foliage: bool,
    // geometric and shading normal, Bevy axes
    ng: vec3<f32>,
    n: vec3<f32>,
}

fn grass_surface(in: VertexOutput, is_front: bool) -> GrassSurf {
    var s: GrassSurf;
    s.base = textureSample(albedo_map, map_sampler, in.uv);
    s.extra = textureSample(extra_map, map_sampler, in.uv);
    s.foliage = params.shading.w < 0.5;
    if s.foliage && saturate(s.base.a * in.edge) - params.surface.x - 0.001 < 0.0 {
        discard;
    }
    // `_TwoSided` back faces negate the tangent-space z only (Core/Foliage's G-buffer PS).
    let back = params.misc.w > 0.5 && !is_front;
    let ng = normalize(in.world_normal);
    var n = select(ng, -ng, back);
    let t4 = in.world_tangent;
    if params.misc.z > 0.5 && dot(t4.xyz, t4.xyz) > 0.0 {
        let xy = (textureSample(normal_map, map_sampler, in.uv).rg * 2.0 - 1.0) * params.surface.y;
        let z = sqrt(saturate(1.0 - dot(xy, xy)));
        let tn = vec3(xy, select(z, -z, back));
        let tg = normalize(t4.xyz - ng * dot(ng, t4.xyz));
        let bt = cross(ng, tg) * sign(t4.w);
        n = normalize(tg * tn.x + bt * tn.y + ng * tn.z);
    }
    s.ng = select(ng, -ng, back);
    s.n = n;
    return s;
}

// Core/Foliage's G-buffer (RT1 = translucency map x `_Translucency`, here its grey average) or
// Rust/Standard's for splat rocks.
@if(RRP_DEFERRED)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<u32> {
    let s = grass_surface(in, is_front);
    let albedo = s.base.rgb * in.tint.rgb;
    let n = mirror(s.n);
    var g: GBuffer;
    if s.foliage {
        g.diffuse = albedo;
        g.occlusion = 1.0 + params.shading.x * (in.tint.a - 1.0);
        g.f0 = s.extra.rgb * params.shading.z;
        g.smoothness = saturate(1.0 - params.surface.z * s.extra.a);
        g.rt2 = rt2_foliage(n, params.surface.w);
    } else {
        let metallic = s.extra.r * params.surface.w;
        g.diffuse = albedo * (1.0 - metallic);
        g.occlusion = 1.0;
        g.f0 = mix(vec3(0.04), albedo, metallic);
        g.smoothness = saturate(s.extra.a * params.surface.z);
        g.rt2 = rt2_standard(n);
    }
    return pack_gbuffer(g);
}

@if(!RRP_DEFERRED)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let s = grass_surface(in, is_front);
    let base = s.base;
    let extra = s.extra;
    let foliage = s.foliage;
    var pbr = pbr_input_new();
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    pbr.world_normal = s.ng;
    pbr.N = s.n;
    pbr.is_orthographic = view.clip_from_view[3].w == 1.0;
    pbr.V = calculate_view(in.world_position, pbr.is_orthographic);
    pbr.flags = MESH_FLAGS_SHADOW_RECEIVER_BIT;
    pbr.material.flags |= STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    pbr.material.base_color = vec4(base.rgb * in.tint.rgb, 1.0);
    if foliage {
        // F0 = 0.08 * _Specular; bevy's F0 = 0.16 * reflectance^2.
        pbr.material.reflectance = vec3(sqrt(params.surface.w * 0.5));
        pbr.material.perceptual_roughness = clamp(params.surface.z * extra.a, 0.089, 1.0);
        pbr.material.metallic = 0.0;
        pbr.diffuse_occlusion = vec3(1.0 + params.shading.x * (in.tint.a - 1.0));
    } else {
        pbr.material.perceptual_roughness = clamp(1.0 - extra.a * params.surface.z, 0.089, 1.0);
        pbr.material.metallic = extra.r * params.surface.w;
    }
    var color = apply_pbr_lighting(pbr);
    color = main_pass_post_lighting_processing(pbr, color);
    return color;
}
