// RRP's directional sun shadow as its Directional Lighting pass samples it (High filter, soft
// cascade blend; our own code from the disassembly). Cascades: src/rrp/cascades.rs, inputs:
// src/rrp/shadow.rs. Vanilla differences: a Vogel disk and interleaved-gradient rotation stand in
// for NGSS's Poisson table and the blue-noise texture; the caster bias is applied to the receiver.

import bevy_pbr::render::{
    mesh_view_bindings::{view, lights, directional_shadow_textures, directional_shadow_textures_comparison_sampler},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
};
import rsf_game::rrp_bindings::{params, gather_sampler};

const TAPS: u32 = 32u;
const CASCADES: u32 = 4u;

// Unit-disc Vogel spiral (golden angle).
fn disk(k: u32) -> vec2<f32> {
    let r = sqrt((f32(k) + 0.5) / f32(TAPS));
    let a = f32(k) * 2.3999632;
    return r * vec2(cos(a), sin(a));
}

fn ign(xy: vec2<f32>) -> f32 {
    return fract(52.982918 * fract(dot(xy, vec2(0.06711056, 0.00583715))));
}

// Layer UV and reverse-Z depth (1 = nearest the sun) of a world point in cascade i.
fn cascade_coords(i: u32, p: vec3<f32>) -> vec3<f32> {
    let c = lights.directional_lights[0].cascades[i].clip_from_world * vec4(p, 1.0);
    let ndc = c.xyz / c.w;
    return vec3(ndc.xy * vec2(0.5, -0.5) + 0.5, ndc.z);
}

// One cascade's PCSS: 16 gathers on the even taps find blockers; the penumbra is the mean depth
// of all 64 gathered texels (blockers or not, as vanilla) minus the receiver's, clamped; then 32
// hardware compare taps at that radius.
fn pcss(i: u32, p: vec3<f32>, rot: mat2x2<f32>) -> f32 {
    let s = cascade_coords(i, p);
    let layer = i32(lights.directional_lights[0].depth_texture_base_index + i);
    let rs = params.shadow_pcss.x;
    var blockers = 0u;
    var sum = 0.0;
    for (var k = 0u; k < TAPS; k += 2u) {
        let g = textureGather(directional_shadow_textures, gather_sampler, s.xy + rot * disk(k) * rs, layer);
        let b = vec4<u32>(vec4(s.z) < g);
        blockers += b.x + b.y + b.z + b.w;
        sum += dot(g, vec4(0.25));
    }
    if blockers == 0u {
        return 1.0;
    }
    if blockers == TAPS * 2u {
        return 0.0;
    }
    let pen = clamp(sum / f32(TAPS / 2u) - s.z, params.shadow_pcss.y, params.shadow_pcss.z);
    let rf = rs * pen;
    var lit = 0.0;
    for (var k = 0u; k < TAPS; k += 1u) {
        lit += textureSampleCompareLevel(
            directional_shadow_textures,
            directional_shadow_textures_comparison_sampler,
            s.xy + rot * disk(k) * rf,
            layer,
            s.z,
        );
    }
    return lit / f32(TAPS);
}

// Vanilla pushes casters in along their normal (normal bias x sin θ) and away from the sun, plus
// the rasterizer's slope bias (SetGlobalDepthBias(1, 1): ~one texel x tan θ); we move the
// receiver the other way.
fn biased(i: u32, p: vec3<f32>, n: vec3<f32>, sin_t: f32) -> vec3<f32> {
    let cos_t = sqrt(1.0 - sin_t * sin_t);
    let slope = params.shadow_data[i].w * min(sin_t / max(cos_t, 1e-3), 10.0);
    let toward_sun = params.shadow_pcss.w + slope;
    return p + n * (params.shadow_data[i].z * sin_t) + params.sun_dir.xyz * toward_sun;
}

// Sun visibility at world point p with normal n (Bevy space): 1 lit, 0 shadowed.
fn sun_shadow(p: vec3<f32>, n: vec3<f32>, frag_xy: vec2<f32>) -> f32 {
    let light = &lights.directional_lights[0];
    if params.sun_color.w < 0.5 || lights.n_directional_lights == 0u
        || ((*light).flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u
        || (*light).num_cascades < CASCADES {
        return 1.0;
    }
    let zv = (view.view_from_world * vec4(p, 1.0)).z;
    let dist_fade = saturate((zv * params.shadow_fade.x + 1.0) * params.shadow_fade.y);
    var strength = dist_fade;
    var blend = 1.0;
    var i = 0u;
    for (; i < CASCADES; i += 1u) {
        let d = p - params.shadow_spheres[i].xyz;
        let d2 = dot(d, d);
        if d2 < params.shadow_spheres[i].w {
            let f = saturate((1.0 - d2 * params.shadow_data[i].x) * params.shadow_fade.z);
            if i == CASCADES - 1u {
                strength = dist_fade * f;
            } else {
                blend = f;
            }
            break;
        }
    }
    strength *= params.shadow_fade.w;
    if i == CASCADES || strength <= 0.0 {
        return 1.0;
    }
    let a = 3.0 * ign(frag_xy);
    let rot = mat2x2(cos(a), -sin(a), sin(a), cos(a));
    let sin_t = sqrt(saturate(1.0 - pow(dot(n, params.sun_dir.xyz), 2.0)));
    var sh = pcss(i, biased(i, p, n, sin_t), rot);
    if blend < 1.0 {
        sh = mix(pcss(i + 1u, biased(i + 1u, p, n, sin_t), rot), sh, blend);
    }
    return 1.0 + strength * (sh - 1.0);
}
