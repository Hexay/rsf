// rsf-game volumetric clouds: the clouds' ambient light, a port of Rust's `CloudAmbientSample`
// kernel from its disassembly, our own code. TOD's two-sample scattering sky (as the Scattering
// pass computes it, without the ground blend) averaged over 64 upper-hemisphere directions from
// the base-2/base-3 Halton sequence. Writes `ambient[0].xyz` (linear). Rust side: src/sky/clouds/.

import rsf_game::rust_clouds_common::Tod;

@group(0) @binding(0) var<uniform> tod: Tod;
@group(0) @binding(1) var<storage, read_write> ambient: array<vec4<f32>>;

const SAMPLES: u32 = 64u;
const LOG2_E: f32 = 1.4426950216293335;
const TWO_PI: f32 = 6.2831854820251465;

fn radical_inverse(index: u32, base: u32) -> f32 {
    var n = index;
    var num = 0u;
    var den = 1u;
    while n > 0u {
        num = num * base + n % base;
        den *= base;
        n /= base;
    }
    return f32(num) / f32(den);
}

fn tod_exp(x: f32) -> f32 {
    return exp2(x * LOG2_E);
}

fn tod_pow(x: f32, y: f32) -> f32 {
    return exp2(log2(x) * y);
}

// TOD's optical-depth fit.
fn scale(c: f32) -> f32 {
    let x = 1.0 - c;
    return tod_exp(x * (x * (x * (x * 5.25 - 6.8) + 3.83) + 0.459) - 0.00287);
}

fn sky(dir: vec3<f32>) -> vec3<f32> {
    let kr = tod.k_radius;
    let ks = tod.k_scale;
    let sun = tod.local_sun_direction.xyz;
    let cam_h = kr.x + ks.w;
    let far = sqrt(dir.y * dir.y * kr.y + kr.w - kr.y) - kr.x * dir.y;
    let start = tod_exp(-ks.w * ks.z) * scale((cam_h * dir.y) / cam_h);
    let seg = far * 0.5;
    let scaled_seg = seg * ks.x;
    let k4pi = tod.k_4pi.xyz + tod.k_4pi.w;
    var p = (dir * seg) * 0.5 + vec3(0.0, cam_h, 0.0);
    var acc = vec3(0.0);
    for (var i = 0; i < 2; i++) {
        let h = max(length(p), 1.0);
        let inv = 1.0 / h;
        let depth = tod_exp((kr.x - h) * ks.z);
        let light = scale(1.0 - dot(sun, p) * inv);
        let cam = scale(1.0 - dot(dir, p) * inv) * 0.25;
        let s = start * 0.25 + depth * (light * 0.25 - cam);
        acc += vec3(tod_exp(k4pi.x * -s), tod_exp(k4pi.y * -s), tod_exp(k4pi.z * -s))
            * (scaled_seg * depth);
        p += dir * seg;
    }
    let base = acc * tod.sun_sky_color.xyz;
    let c = dot(sun, dir);
    let c2 = c * c;
    let night = (1.0 - dir.y * 0.75) * tod.moon_sky_color.xyz * tod.params2.x;
    var col = vec3(
        tod_pow(night.x, tod.params.w),
        tod_pow(night.y, tod.params.w),
        tod_pow(night.z, tod.params.w),
    );
    let halo = tod_pow(max(dot(dir, tod.local_moon_direction.xyz), 0.0), tod.params2.y);
    col = tod.moon_halo_color.xyz * halo + col;
    col = (c2 * 0.75 + 0.75) * (base * tod.k_sun.xyz) + col;
    let bm = tod.k_beta_mie;
    let mie = ((c * c + 1.0) * bm.x) / tod_pow(bm.z * c + bm.y, 1.5);
    col = mie * (base * tod.k_sun.w) + col;
    col = tod.params.z * (tod.fog_color.xyz - col) + col;
    col *= tod.params.y;
    return vec3(tod_pow(col.x, tod.params.x), tod_pow(col.y, tod.params.x), tod_pow(col.z, tod.params.x));
}

@compute @workgroup_size(1, 1, 1)
fn ambient_sample() {
    var sum = vec3(0.0);
    for (var i = 0u; i < SAMPLES; i++) {
        let u = radical_inverse(i + 1u, 2u);
        let v = radical_inverse(i + 1u, 3u);
        let r = sqrt(u);
        let a = TWO_PI * v;
        let d = vec3(r * cos(a), 1.0 - sqrt(1.0 - u), r * sin(a));
        sum += sky(d * inverseSqrt(dot(d, d)));
    }
    ambient[0] = vec4(sum * (1.0 / f32(SAMPLES)), 0.0);
}
