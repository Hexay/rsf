// rsf-game volumetric clouds: the cumulus density field of Rust's CloudMarch kernel (weather map
// coverage, height profiles, detail-noise erosion) and the sun-ward optical depth through it,
// ported from the kernel's disassembly (our own code). Used by rust_clouds_march.wesl.

import rsf_game::rust_clouds_common::Clouds;

@group(0) @binding(0) var<uniform> clouds: Clouds;
@group(0) @binding(1) var weather_map: texture_2d<f32>;
@group(0) @binding(2) var detail_noise: texture_3d<f32>;
@group(0) @binding(5) var weather_sampler: sampler;
@group(0) @binding(6) var detail_sampler: sampler;

const INV_SHELL: f32 = 0.0005970149;

// The kernel raises with log2/exp2 (pow(0, y) = 0); keep that shape everywhere.
fn pw(x: f32, y: f32) -> f32 {
    return exp2(log2(x) * y);
}

fn s3(x: f32) -> f32 {
    return x * x * (3.0 - 2.0 * x);
}

fn wind_dir() -> vec2<f32> {
    return normalize(clouds.ground.zw) * clouds.shape.z;
}

// 0..1 through the cumulus shell (2500-4175 m above the ground sphere).
fn shell_height(p: vec3<f32>) -> f32 {
    return saturate((length(p) - (clouds.ground.x + 2500.0)) * INV_SHELL);
}

// The coverage/shape part of a density sample (no high-frequency detail yet).
struct Shape {
    cov_c: f32,
    cov_h: f32,
    log_cov_h: f32,
    dt: f32,
    erosion: f32,
    top: f32,
    bottom: f32,
    // 1 - covered fraction, the coverage remap's floor
    floor_c: f32,
    // remapped shape x bottom profile
    rb: f32,
    // rb x cov_h
    base: f32,
}

fn shape(p: vec3<f32>, h: f32, horizon: f32) -> Shape {
    var s: Shape;
    let h67 = h * 0.67;
    let shear = wind_dir() * s3(saturate((h * 0.67 - 0.05) * 4.0));
    let wuv = (p.xz - shear) * clouds.ground.y + clouds.scroll.xy + 0.5;
    let cov = textureSampleLevel(weather_map, weather_sampler, wuv, 0.0).x;
    s.cov_c = cov * clouds.density.y;
    s.cov_h = horizon * s.cov_c;
    s.log_cov_h = log2(s.cov_h);
    let pc = exp2(s.log_cov_h * clouds.detail2.w);
    let ht = s3(saturate((h * 0.67 - clouds.density.x) * 20.0));
    s.dt = pc * ht;
    let q = vec3(p.x - clouds.scroll.z * 4.0 + shear.x * 0.5, p.y - clouds.cam_pos.w * 35.0,
                 p.z - clouds.scroll.w * 4.0 + shear.y * 0.5);
    let n = textureSampleLevel(detail_noise, detail_sampler, q * 0.0002, 0.0).z;
    s.erosion = 1.0 - (((1.0 - pc * ht) * 0.5 + s.dt) * h67) * n;
    let top_inv = 1.0 / (clouds.profile.y * clouds.shape.y - clouds.profile.x);
    s.top = sqrt(1.0 - s3(saturate(top_inv * (h * 0.67 - clouds.profile.x))));
    let bottom_inv = 1.0 / (clouds.profile.w - clouds.profile.z);
    s.bottom = s3(saturate(bottom_inv * (h * 0.67 - clouds.profile.z)));
    s.floor_c = 1.0 - s.cov_c * horizon;
    let shaped = min(max(s.erosion * s.top, s.floor_c), 1.0) - s.floor_c;
    s.rb = saturate(shaped / (1.0 - s.floor_c)) * s.bottom;
    s.base = s.cov_h * s.rb;
    return s;
}

// High-frequency wisps/billows erosion of a positive base density.
fn detail(p: vec3<f32>, h: f32, s: Shape, density: f32, lod: f32) -> f32 {
    let k = (min(s3(saturate((h * 0.67 - 0.03) * 3.7037036)), 1.0) + 1.0) * 0.75 - 0.5;
    let w = wind_dir() * 0.5 * k;
    let q = vec3(p.x - clouds.scroll.z * 8.0 + w.x, p.y - clouds.cam_pos.w * 10.0,
                 p.z - clouds.scroll.w * 8.0 + w.y);
    let d = textureSampleLevel(detail_noise, detail_sampler, q * clouds.detail.x, lod);
    let f = exp2(log2(density) * vec2(clouds.detail2.z, clouds.detail2.y));
    let m = f * (d.yw - d.xz) + d.xz;
    let wisp = pw(m.x, clouds.detail2.x);
    let billow = exp2(log2(m.y) * clouds.detail.z) * clouds.detail.y;
    let te = sqrt(1.0 - s.top * s.erosion) * pw(s.bottom, 0.4);
    let c = 1.0 - clamp(s.cov_h, 0.0, 0.3) * 3.3333333;
    let ws = h * 0.67 * wisp * (s3(c) * (clouds.detail.w * 3.0)) * 3.0;
    let e = s.dt * (billow * te - ws) + ws;
    return saturate(density - e * (1.0 - s.rb * s.cov_h));
}

fn final_density(x: f32, dt: f32) -> f32 {
    let ds = clouds.density.z * clouds.density.z;
    let k = clouds.shape.x * 0.29999995 + 1.0;
    let e = dt * (1.0 - k) + k;
    return min(exp2(log2(x * (ds * ds)) * e * clouds.density.w), 1.0);
}

// Optical depth toward the sun: 6 growing steps (30 m x i), detail on the first three.
fn light_depth(p0: vec3<f32>, horizon: f32, lod: f32) -> f32 {
    let l30 = clouds.light_dir.xyz * 30.0;
    var p = p0;
    var od = 0.0;
    for (var i = 0; i < 6; i++) {
        let seg = l30 * f32(i + 1);
        p += seg;
        let h = shell_height(p);
        if h >= 1.0 {
            break;
        }
        let s = shape(p, h, horizon);
        var dens = s.base;
        if i < 3 && dens > 0.0 {
            dens = detail(p, h, s, dens, f32(i) * 0.5 + lod);
        }
        od += final_density(saturate(dens), s.dt) * length(seg);
    }
    return od;
}
