// Vanilla's four G-buffer targets, as a translated vanilla pass wrote them, into the packed
// Rgba32Uint G-buffer (layout: rrp_gbuffer.wesl). Plain WGSL: run on the bare device by rsf-game
// (mat_xlate/pack.rs) and by shader-oracle. Texels the pass left cleared are discarded.

// RT0 and RT1 through a non-sRGB view: the stored bytes are already the packed form.
@group(0) @binding(0) var rt0: texture_2d<f32>;
@group(0) @binding(1) var rt1: texture_2d<f32>;
@group(0) @binding(2) var rt2: texture_2d<f32>;
@group(0) @binding(3) var rt3: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

// see bevy_pbr::rgb9e5::vec3_to_rgb9e5_ (what rrp_gbuffer.wesl packs emission with).
fn rgb9e5(rgb_in: vec3<f32>) -> u32 {
    let rgb = clamp(rgb_in, vec3<f32>(0.0), vec3<f32>(65408.0));
    let maxrgb = max(rgb.r, max(rgb.g, rgb.b));
    let biased = i32((bitcast<u32>(maxrgb) & 0x7F800000u) >> 23u) - 127;
    var exp_shared = max(-16, biased) + 16;
    var denom = exp2(f32(exp_shared - 24));
    if i32(floor(maxrgb / denom + 0.5)) == 512 {
        denom *= 2.0;
        exp_shared += 1;
    }
    let n = vec3<u32>(floor(rgb / denom + 0.5));
    return (u32(exp_shared) << 27u) | (n.b << 18u) | (n.g << 9u) | n.r;
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<u32> {
    let at = vec2<i32>(pos.xy);
    let n = vec4<u32>(round(textureLoad(rt2, at, 0) * vec4<f32>(1023.0, 1023.0, 1023.0, 3.0)));
    let z = n.x | (n.y << 10u) | (n.z << 20u) | (n.w << 30u);
    if z == 0u {
        discard;
    }
    return vec4<u32>(
        pack4x8unorm(textureLoad(rt0, at, 0)),
        pack4x8unorm(textureLoad(rt1, at, 0)),
        z,
        rgb9e5(textureLoad(rt3, at, 0).rgb),
    );
}
