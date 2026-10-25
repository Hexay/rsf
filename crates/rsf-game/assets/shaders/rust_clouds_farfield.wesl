// rsf-game volumetric clouds (our own code): the far-field atmosphere, a port of Rust's
// AtmosphereFarField compute kernel from its disassembly. Per texel it marches from the far plane
// (planet-centred frame) out to the top of the cloud shell through exponential haze, lighting each
// step with TOD's sky scattering (same maths as rust_sky.wesl), the cloud ambient light and the
// cloud shadow map. Output: rgb in-scattered light, a = transmittance; the sky composite applies
// it as sky * a + rgb. Rust side: src/sky/clouds/.

import rsf_game::rust_clouds_common::{Clouds, Tod};

@group(0) @binding(0) var<uniform> clouds: Clouds;
@group(0) @binding(1) var<uniform> tod: Tod;
@group(0) @binding(2) var<storage, read> ambient: array<vec4<f32>>;
@group(0) @binding(3) var cloud_shadow_map: texture_2d<f32>;
@group(0) @binding(4) var shadow_sampler: sampler;
@group(0) @binding(5) var output: texture_storage_2d<rgba16float, write>;

const SHELL_TOP: f32 = 4175.0;

fn scale_exp(c: f32) -> f32 {
    let x = 1.0 - c;
    return exp(-0.00287 + x * (0.459 + x * (3.83 + x * (-6.8 + x * 5.25))));
}

// Octahedral unit vector of `ndc` (the reflection render type).
fn octahedral(ndc: vec2<f32>) -> vec3<f32> {
    let a = vec3(1.0) - abs(vec3(ndc.x, ndc.y, ndc.x));
    let z = a.x - abs(ndc.y);
    let s = select(vec2(-1.0), vec2(1.0), ndc >= vec2(0.0));
    let folded = s * a.yz;
    let xy = select(folded, ndc, z >= 0.0);
    return normalize(vec3(xy, z));
}

// TOD's sky along `dir` split as the pass combines it: x = night sky + Rayleigh, y = Mie + moon
// halo (the part the cloud shadow dims).
struct Sky {
    rayleigh: vec3<f32>,
    mie: vec3<f32>,
}

fn tod_sky(dir: vec3<f32>) -> Sky {
    let c = dot(dir, tod.local_sun_direction.xyz);
    let ray = normalize(vec3(dir.x, max(dir.y, 0.0), dir.z));
    let kr = tod.k_radius;
    let ks = tod.k_scale;
    let cam_h = kr.x + ks.w;
    let far = sqrt(ray.y * ray.y * kr.y + kr.w - kr.y) - kr.x * ray.y;
    let start = exp(-ks.w * ks.z) * scale_exp(ray.y * cam_h / cam_h);
    let seg = far * 0.5;
    let seg_scaled = seg * ks.x;
    var p = vec3(0.0, cam_h, 0.0) + ray * seg * 0.5;
    let k4 = tod.k_4pi.xyz + tod.k_4pi.w;
    var acc = vec3(0.0);
    for (var i = 0; i < 2; i++) {
        let h = max(length(p), 1.0);
        let inv_h = 1.0 / h;
        let depth = exp((kr.x - h) * ks.z);
        let sun = scale_exp(dot(tod.local_sun_direction.xyz, p) * inv_h);
        let view = scale_exp(dot(ray, p) * inv_h);
        let s = depth * (sun * 0.25 - view * 0.25) + start * 0.25;
        acc += exp(-s * k4) * (seg_scaled * depth);
        p += ray * seg;
    }
    let base = acc * tod.sun_sky_color.xyz;
    let night_k = 1.0 - max(dir.y, 0.0001) * 0.75;
    let night = pow(night_k * tod.moon_sky_color.xyz * tod.params2.x, vec3(tod.params.w));
    var out: Sky;
    out.rayleigh = (c * c * 0.75 + 0.75) * (base * tod.k_sun.xyz) + night;
    let mie = tod.k_beta_mie.x * (1.0 + c * c) / pow(tod.k_beta_mie.z * c + tod.k_beta_mie.y, 1.5);
    let halo = pow(max(dot(dir, tod.local_moon_direction.xyz), 0.0), tod.params2.y);
    out.mie = mie * (base * tod.k_sun.w) + halo * tod.moon_halo_color.xyz;
    return out;
}

// Light reaching `p` through the clouds: the shadow map's optical depth along the sun ray.
fn cloud_shadow(p: vec3<f32>, near_far: vec2<f32>) -> f32 {
    let c = clouds.cloud_shadow_view_proj * vec4(p, 1.0);
    let s = c.xyz / c.w;
    let uv = s.xy * 0.5 + 0.5;
    if any(uv < vec2(0.0)) || any(vec2(1.0) < uv) {
        return 1.0;
    }
    let t = (clamp(s.z, -1.0, 1.0) + 1.0) * (near_far.y - near_far.x) * 0.5 + near_far.x;
    let t_c = min(max(t, near_far.x), near_far.y);
    let m = textureSampleLevel(cloud_shadow_map, shadow_sampler, uv, 0.0).xyz;
    let od = min(max(t_c - m.x, 0.0) * m.y, m.z);
    return exp(-od * clouds.atmos.y);
}

@compute @workgroup_size(8, 8, 1)
fn far_field(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = clouds.output.xy;
    if any(id.xy >= vec2<u32>(size)) {
        return;
    }
    let ndc = ((vec2<f32>(id.xy) / size + 0.5 / size) * 2.0 - 1.0);
    let reflection = clouds.steps.x == 1;
    let m = clouds.camera_inv_view_proj;
    let xy = m[0] * ndc.x - m[1] * ndc.y;
    let far_h = xy + m[3];
    let near_h = xy + m[2] + m[3];
    var origin = far_h.xyz / far_h.w;
    let view = normalize(origin - near_h.xyz / near_h.w);
    var dir = normalize((clouds.world2sky * vec4(view, 0.0)).xyz);
    if reflection {
        origin = clouds.cam_pos.xyz;
        dir = octahedral(ndc);
    }
    let sky = tod_sky(dir);
    let radius = clouds.ground.x;
    origin.y += radius;
    let top = radius + SHELL_TOP;
    let b = dot(dir, origin);
    let a = dot(dir, dir);
    let disc = sqrt((2.0 * b) * (2.0 * b) - a * (dot(origin, origin) - top * top) * 4.0);
    let t_exit = max(-b * 2.0 + disc, -b * 2.0 - disc) / (a + a);
    let count = select(128, 256, reflection);
    let dt = t_exit / f32(count);
    let sun_up = saturate(tod.local_sun_direction.y) * 0.5 + 1.0;
    let amb_raw = ambient[0].xyz * clouds.color_scale.w * 1.5;
    let lum = dot(amb_raw * sun_up, vec3(0.2126, 0.7152, 0.0722));
    let amb = clouds.color_misc.x * (amb_raw * sun_up - lum) + lum;
    let lit_sky = sky.rayleigh - amb * 0.5;
    let ground_t = saturate(-dir.y);
    let near_far = clouds.atmos.zw;
    var acc = vec4(0.0, 0.0, 0.0, 1.0);
    var t = dt;
    for (var i = 0; i < count && t_exit >= t; i++) {
        let p = dir * t + origin;
        let h = length(p) - radius;
        let extinction = exp2(-h * clouds.haze.y * 0.014427) * clouds.haze.x;
        let trans = exp(-dt * extinction);
        let shadow = cloud_shadow(p, near_far);
        var col = pow(shadow, 0.05) * lit_sky + amb * 0.5 + sky.mie * shadow;
        col = mix(col, tod.ground_color.xyz, ground_t);
        col = mix(col, tod.fog_color.xyz, tod.params.z);
        col = pow(col * tod.params.y, vec3(tod.params.x));
        acc = vec4(acc.xyz + (col - col * trans) * acc.w, acc.w * trans);
        t += dt;
    }
    textureStore(output, id.xy, acc);
}
