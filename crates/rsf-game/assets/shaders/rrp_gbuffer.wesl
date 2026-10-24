// Rust Render Pipeline G-buffer (our own code, from the client's G-buffer pixel shaders): the four
// vanilla targets packed into Bevy's Rgba32Uint deferred texture, bit-exact to what vanilla's
// formats would store. Rust side: src/rrp/ (CPU decode for dumps: src/rrp/gbuffer.rs).
//   x = RT0 RGBA8_SRGB (diffuse, occlusion)   y = RT1 RGBA8_SRGB (F0 | translucency, smoothness)
//   z = RT2 RGB10A2 (normal, material tag)    w = RT3 emission as RGB9E5 (vanilla: RGBA16F)

import bevy_pbr::render::rgb9e5::{vec3_to_rgb9e5_, rgb9e5_to_vec3_};

struct GBuffer {
    diffuse: vec3<f32>,
    occlusion: f32,
    // Standard: F0. Foliage: translucency colour.
    f0: vec3<f32>,
    smoothness: f32,
    // RT2's four UNORM channels as integers (10, 10, 10, 2 bits).
    rt2: vec4<u32>,
    emission: vec3<f32>,
}

fn srgb_encode(c: vec3<f32>) -> vec3<f32> {
    let x = saturate(c);
    return select(1.055 * pow(x, vec3(1.0 / 2.4)) - 0.055, x * 12.92, x <= vec3(0.0031308));
}

fn srgb_decode(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

// The shaders' octahedral fold: z kept at least 1/512 in magnitude for the L1 norm.
fn oct_fold(n: vec3<f32>) -> vec2<f32> {
    let z = sign(n.z) * max(abs(n.z), 1.0 / 512.0);
    let p = n.xy / (abs(n.x) + abs(n.y) + abs(z));
    if z < 0.0 {
        return (1.0 - abs(p.yx)) * select(vec2(-1.0), vec2(1.0), p >= vec2(0.0));
    }
    return p;
}

fn oct_unfold(p: vec2<f32>) -> vec3<f32> {
    let z = 1.0 - abs(p.x) - abs(p.y);
    var xy = p;
    if z < 0.0 {
        xy = (1.0 - abs(p.yx)) * select(vec2(-1.0), vec2(1.0), p >= vec2(0.0));
    }
    return normalize(vec3(xy, z));
}

// Standard layout (tag 0): 12 bits per axis, high 10 bits in x/y, the two low pairs in z.
fn rt2_standard(n_unity: vec3<f32>) -> vec4<u32> {
    let u = vec2<u32>((oct_fold(n_unity) * 0.5 + 0.5) * 4095.0 + 0.5);
    let hi = (u >> vec2(2u)) & vec2(1023u);
    return vec4(hi, ((u.x & 3u) << 2u) | (u.y & 3u), 0u);
}

// Core/Foliage layout (tag 1): plain octahedral xy, z = 512 + round(_Specular * 63) << 2.
fn rt2_foliage(n_unity: vec3<f32>, specular: f32) -> vec4<u32> {
    let xy = vec2<u32>(round(saturate(oct_fold(n_unity) * 0.5 + 0.5) * 1023.0));
    let s = u32(saturate(specular) * 63.0 + 0.5);
    return vec4(xy, 512u + (s << 2u), 1u);
}

fn pack_gbuffer(g: GBuffer) -> vec4<u32> {
    let r2 = g.rt2;
    return vec4(
        pack4x8unorm(vec4(srgb_encode(g.diffuse), g.occlusion)),
        pack4x8unorm(vec4(srgb_encode(g.f0), g.smoothness)),
        (r2.x & 1023u) | ((r2.y & 1023u) << 10u) | ((r2.z & 1023u) << 20u) | ((r2.w & 3u) << 30u),
        vec3_to_rgb9e5_(max(g.emission, vec3(0.0))),
    );
}

fn unpack_gbuffer(w: vec4<u32>) -> GBuffer {
    var g: GBuffer;
    let rt0 = unpack4x8unorm(w.x);
    let rt1 = unpack4x8unorm(w.y);
    g.diffuse = srgb_decode(rt0.rgb);
    g.occlusion = rt0.a;
    g.f0 = srgb_decode(rt1.rgb);
    g.smoothness = rt1.a;
    g.rt2 = vec4(w.z & 1023u, (w.z >> 10u) & 1023u, (w.z >> 20u) & 1023u, w.z >> 30u);
    g.emission = rgb9e5_to_vec3_(w.w);
    return g;
}

// Every written texel has a non-zero RT2 (a unit normal never encodes to all zeros).
fn has_gbuffer(w: vec4<u32>) -> bool {
    return w.z != 0u;
}

// Vanilla's material code: round(RT2.w * 3) | ((u(RT2.z * 1023) >> 6) & 12); foliage = 9.
fn material_code(g: GBuffer) -> u32 {
    return g.rt2.w | ((g.rt2.z >> 6u) & 12u);
}

// The world normal (Unity axes) by layout.
fn gbuffer_normal(g: GBuffer) -> vec3<f32> {
    if (material_code(g) & 1u) != 0u {
        return oct_unfold(vec2<f32>(g.rt2.xy) / 1023.0 * 2.0 - 1.0);
    }
    let lo = g.rt2.z & 255u;
    let x = ((g.rt2.x << 2u) | (lo >> 2u)) & 4095u;
    let y = ((g.rt2.y << 2u) | (lo & 3u)) & 4095u;
    return oct_unfold(vec2<f32>(f32(x), f32(y)) / 2048.0 - 1.0);
}
