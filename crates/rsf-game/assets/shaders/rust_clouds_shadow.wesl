// rsf-game volumetric clouds (our own code): the cloud shadow map, a port of Rust's
// CloudShadowMarch compute kernel from its disassembly. One ray per texel through the cumulus
// shell (ground radius + 2500..4175 m, planet-centred frame), with the cumulus density of the
// cloud march (rust_clouds_march.wesl evaluates the same field).
// Output texel: x = distance to the first cloud hit (ray length when nothing is hit), y = mean
// density of the hits, z = optical depth, w = 1. Rust side: src/sky/clouds/.

import rsf_game::rust_clouds_common::Clouds;

@group(0) @binding(0) var<uniform> clouds: Clouds;
@group(0) @binding(1) var weather_map: texture_2d<f32>;
@group(0) @binding(2) var detail_noise: texture_3d<f32>;
@group(0) @binding(3) var weather_sampler: sampler;
@group(0) @binding(4) var detail_sampler: sampler;
@group(0) @binding(5) var output: texture_storage_2d<rgba16float, write>;

const SHELL_BOTTOM: f32 = 2500.0;
const SHELL_TOP: f32 = 4175.0;
const INV_SHELL: f32 = 0.000597;

fn smooth01(x: f32) -> f32 {
    return x * x * (3.0 - 2.0 * x);
}

fn powf(x: f32, y: f32) -> f32 {
    return exp2(log2(x) * y);
}

// Entry distance of the ray `o + t d` into the sphere of radius `r` around the planet centre.
fn sphere_entry(o: vec3<f32>, d: vec3<f32>, r: f32) -> f32 {
    let os = o / r;
    let ds = d / r;
    let a = dot(ds, ds);
    let b = dot(os, ds);
    let c = dot(os, os) - 1.0;
    return (1.0 / a) * (-b - sqrt(b * b - a * c));
}

// Per-ray constants of the density field.
struct Field {
    shear: vec2<f32>,
    horizon: f32,
    inv_top: f32,
    inv_bottom: f32,
    density4: f32,
    wisps3: f32,
    soften: f32,
}

fn field() -> Field {
    var f: Field;
    let wind = clouds.ground.zw;
    f.shear = wind * inverseSqrt(dot(wind, wind)) * clouds.shape.z;
    f.horizon = smooth01(min(1.0 / max(clouds.shape.w, 0.0001), 1.0));
    f.inv_top = 1.0 / (clouds.profile.y * clouds.shape.y - clouds.profile.x);
    f.inv_bottom = 1.0 / (clouds.profile.w - clouds.profile.z);
    let ds = clouds.density.z * clouds.density.z;
    f.density4 = ds * ds;
    f.wisps3 = clouds.detail.w * 3.0;
    f.soften = clouds.shape.x * 0.3 + 1.0;
    return f;
}

// Cumulus density at `p` (planet-centred metres): weather coverage, height profile, base noise
// erosion, then billow/wisp detail erosion.
fn density(p: vec3<f32>, f: Field) -> f32 {
    let time = clouds.cam_pos.w;
    let hf = saturate((length(p) - (clouds.ground.x + SHELL_BOTTOM)) * INV_SHELL);
    let h = hf * 0.67;
    let lean = smooth01(saturate((hf * 0.67 - 0.05) * 4.0));
    let wuv = (p.xz - f.shear * lean) * clouds.ground.y + clouds.scroll.xy + 0.5;
    let weather = textureSampleLevel(weather_map, weather_sampler, wuv, 0.0).x;
    let cov = weather * clouds.density.y;
    let covh = f.horizon * cov;
    let type_d = powf(covh, clouds.detail2.w);
    let type_h = smooth01(saturate((h - clouds.density.x) * 20.0));
    let type_mix = type_h * type_d;
    let bxz = p.xz - clouds.scroll.zw * 4.0 + f.shear * lean * 0.5;
    let base_uv = vec3(bxz.x, p.y - time * 35.0, bxz.y) * 0.0002;
    let base = textureSampleLevel(detail_noise, detail_sampler, base_uv, 0.0).z;
    let erode = 1.0 - h * ((1.0 - type_mix) * 0.5 + type_mix) * base;
    let top = sqrt(1.0 - smooth01(saturate(f.inv_top * (h - clouds.profile.x))));
    let bottom = smooth01(saturate(f.inv_bottom * (h - clouds.profile.z)));
    let floor_v = 1.0 - cov * f.horizon;
    let shaped = min(max(floor_v, erode * top), 1.0);
    let profile = bottom * saturate((shaped - floor_v) / (1.0 - floor_v));
    var d = covh * profile;
    if 0.0 < d {
        let dxz0 = p.xz - clouds.scroll.zw * 8.0;
        var k = min(smooth01(saturate((hf * 0.67 - 0.03) * 3.703704)), 1.0);
        k = (k + 1.0) * 0.75 - 0.5;
        let dxz = dxz0 + f.shear * 0.5 * k;
        let duv = vec3(dxz.x, p.y - time * 10.0, dxz.y) * clouds.detail.x;
        let n = textureSampleLevel(detail_noise, detail_sampler, duv, 0.0);
        let ld = log2(d);
        let wisp_t = exp2(ld * clouds.detail2.z);
        let billow_t = exp2(ld * clouds.detail2.y);
        let wisp_n = n.x + wisp_t * (n.y - n.x);
        let billow_n = n.z + billow_t * (n.w - n.z);
        var wisp = powf(wisp_n, clouds.detail2.x);
        let billow = powf(billow_n, clouds.detail.z) * clouds.detail.y;
        let billow_w = sqrt(1.0 - top * erode) * powf(bottom, 0.4);
        let thin = smooth01(1.0 - min(max(covh, 0.0), 0.3) * 3.333333);
        wisp = h * wisp * (f.wisps3 * thin) * 3.0;
        let detail = type_mix * (billow * billow_w - wisp) + wisp;
        d = saturate(d - detail * (1.0 - profile * covh));
    }
    d = saturate(d);
    let curve = (type_mix * (1.0 - f.soften) + f.soften) * clouds.density.w;
    return min(exp2(log2(f.density4 * d) * curve), 1.0);
}

@compute @workgroup_size(8, 8, 1)
fn shadow_march(@builtin(global_invocation_id) id: vec3<u32>) {
    let ndc = vec2<f32>(id.xy) / clouds.output.xy * 2.0 - 1.0;
    let m = clouds.shadow_inv_view_proj;
    let xy = m[0] * ndc.x + m[1] * ndc.y;
    let p0h = xy + m[3];
    let p1h = xy + m[2] + m[3];
    let p0 = p0h.xyz / p0h.w;
    let ray = p1h.xyz / p1h.w - p0;
    let dir = normalize(ray);
    let t_top = sphere_entry(p0, dir, clouds.ground.x + SHELL_TOP);
    let t_bottom = sphere_entry(p0, dir, clouds.ground.x + SHELL_BOTTOM);
    let steps = clouds.block.z;
    let dt = (t_bottom - t_top) / f32(steps);
    let f = field();
    var t = t_top;
    var first = -1.0;
    var sum = 0.0;
    var depth = 0.0;
    var hits = 0;
    for (var i = 0; t_bottom >= t && i < steps; i++) {
        let d = density(p0 + dir * t, f);
        if 0.0 < d {
            first = select(first, t, first < 0.0);
            sum += d;
            depth += d * dt;
            hits += 1;
            if sum >= 1.0 {
                break;
            }
        }
        t += dt;
    }
    var texel = vec4(length(ray), 0.0, 0.0, 1.0);
    if 0 < hits {
        texel = vec4(first, sum / f32(hits), depth, 1.0);
    }
    textureStore(output, id.xy, texel);
}
