// Inputs of rsf-game's RRP deferred lighting pass (our own code; Rust side src/rrp/lighting.rs).
// Group 0/1 are bevy_pbr's mesh view bind groups (view, lights, shadow maps, G-buffer).

struct RrpParams {
    // Bevy world axes, towards the sun/moon.
    sun_dir: vec4<f32>,
    // Linear light colour in Unity units (RRP's `_LightColor`); w > 0.5: sample shadows.
    sun_color: vec4<f32>,
    // Unity's ambient_SHAr, SHAg, SHAb, SHBr, SHBg, SHBb, SHC (Unity world axes).
    sh: array<vec4<f32>, 7>,
    // x Unity -> Bevy radiance scale, y log2(128 / sky cube face): Unity's 128 px probe mips,
    // z global_SkyReflection_HDR.x (probe intensity, linear)
    misc: vec4<f32>,
    // Per cascade: selection sphere (centre, (r - filter)²); (1/(r - filter)², filter size,
    // receiver normal offset, texel size). Bevy world space.
    shadow_spheres: array<vec4<f32>, 4>,
    shadow_data: array<vec4<f32>, 4>,
    // RRP's _ShadowDistanceFade xyz; w TOD's shadow strength.
    shadow_fade: vec4<f32>,
    // x PCSS search radius (layer UV), y/z penumbra clamp (depth units), w receiver depth bias (m).
    shadow_pcss: vec4<f32>,
}

@group(2) @binding(0) var<uniform> params: RrpParams;
@group(2) @binding(1) var depth_texture: texture_depth_2d;
@group(2) @binding(2) var pfgd_lut: texture_2d<f32>;
@group(2) @binding(3) var env_brdf_lut: texture_2d<f32>;
@group(2) @binding(4) var sky_cube: texture_cube<f32>;
@group(2) @binding(5) var lut_sampler: sampler;
@group(2) @binding(6) var cube_sampler: sampler;
@group(2) @binding(7) var gather_sampler: sampler;

const INV_PI: f32 = 0.31830988;

// The sky reflection probe along a Bevy-space direction at a Unity mip level.
fn sky(dir: vec3<f32>, unity_mip: f32) -> vec3<f32> {
    return textureSampleLevel(sky_cube, cube_sampler, dir, max(unity_mip - params.misc.y, 0.0)).rgb * params.misc.z;
}

// Unity's SHEvalLinearL0L1 + L2 on a Unity-space normal.
fn sh_eval(n: vec3<f32>) -> vec3<f32> {
    let n4 = vec4(n, 1.0);
    let b = n.xyzz * n.yzzx;
    let l01 = vec3(dot(params.sh[0], n4), dot(params.sh[1], n4), dot(params.sh[2], n4));
    let l2 = vec3(dot(params.sh[3], b), dot(params.sh[4], b), dot(params.sh[5], b));
    return l01 + l2 + params.sh[6].rgb * (n.x * n.x - n.y * n.y);
}

// RRP's preintegrated GGX table at (sqrt(N.V), perceptual roughness), half-texel inset.
fn pfgd(sqrt_nv: f32, p: f32) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(pfgd_lut));
    let uv = vec2(sqrt_nv, p) * (1.0 - 1.0 / size) + 0.5 / size;
    return textureSampleLevel(pfgd_lut, lut_sampler, uv, 0.0).xyz;
}

fn pow5(x: f32) -> f32 {
    let x2 = x * x;
    return x2 * x2 * x;
}
