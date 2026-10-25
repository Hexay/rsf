// rsf-game volumetric clouds: port of Rust's CloudMarch compute kernel from its disassembly (our
// own code). Marches the cumulus shell (rust_clouds_density) and the cirrus shell (15000-15250 m)
// from a camera pinned at the top of the ground sphere. Output texel = (direct-light term,
// ambient term, haze weight, opacity), as the sky composite reads it:
// sky * (1 - a) + x * sun + y * ambient + far-field * z. Depth = transmittance-weighted distance.

import rsf_game::rust_clouds_density::{
    clouds, pw, s3, shape, detail, final_density, light_depth, INV_SHELL,
};

@group(0) @binding(3) var cirrus_map: texture_2d<f32>;
@group(0) @binding(4) var blue_noise: texture_2d<f32>;
@group(0) @binding(7) var cirrus_sampler: sampler;
@group(0) @binding(8) var blue_sampler: sampler;
@group(0) @binding(9) var output: texture_storage_2d<rgba16float, write>;
@group(0) @binding(10) var cloud_depth: texture_storage_2d<r32float, write>;

const PI4: f32 = 0.7853982;
const LOG2E: f32 = 1.442695;

fn hg(c: f32, g: f32) -> f32 {
    return (1.0 - g * g) / pw(1.0 + g * g - (c * g + c * g), 1.5);
}

// Far intersection with a sphere of radius `r` around the origin (the camera is inside).
fn exit_distance(o: vec3<f32>, d: vec3<f32>, r: f32) -> f32 {
    let b = dot(d, o);
    let a = dot(d, d);
    let s = sqrt((b + b) * (b + b) - (dot(o, o) - r * r) * (a * 4.0));
    return max(-b * 2.0 + s, -b * 2.0 - s) / (a + a);
}

// Reflection renders (_RenderType 1) cover the sphere with an octahedral map.
fn octahedral(n: vec2<f32>) -> vec3<f32> {
    let z = 1.0 - abs(n.x) - abs(n.y);
    let sx = select(-1.0, 1.0, n.x >= 0.0);
    let sy = select(-1.0, 1.0, n.y >= 0.0);
    let xy = select(vec2(sx * (1.0 - abs(n.y)), sy * (1.0 - abs(n.x))), n, z >= 0.0);
    return normalize(vec3(xy, z));
}

fn view_ray(n: vec2<f32>) -> vec3<f32> {
    let m = clouds.cam_proj_inv;
    let a = m[0] * n.x + m[1] * -n.y;
    let p1 = a + m[2] + m[3];
    let p0 = a + m[3];
    let v = normalize(p0.xyz / p0.w - p1.xyz / p1.w);
    let w = clouds.world2sky;
    return normalize(w[1].xyz * v.y + w[0].xyz * v.x + w[2].xyz * v.z);
}

struct Accum {
    direct: f32,
    ambient: f32,
    haze: f32,
    alpha: f32,
    tr: f32,
    dist_sum: f32,
    weight: f32,
}

fn march_cumulus(o: vec3<f32>, d: vec3<f32>, t0: f32, t1: f32, cos_l: f32, id: vec2<u32>) -> Accum {
    var a = Accum(0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    let bn_uv = vec2<f32>(id) * 0.03125 + clouds.output.zw;
    let blue = textureSampleLevel(blue_noise, blue_sampler, bn_uv, 0.0).x;
    let night = saturate((0.09 - clouds.atmos.x) * 11.111111);
    let e = clouds.eccentricity;
    let sun = max(hg(cos_l, e.x) * PI4, hg(cos_l, e.y) * PI4);
    let moon = max(hg(cos_l, e.z) * PI4, hg(cos_l, e.w) * PI4);
    let phase = night * (moon - sun) + sun;
    let sy = saturate(d.y);
    let lo = f32(clouds.steps.z);
    var n = trunc(sy * (f32(clouds.steps.y) - lo) + lo);
    n = select(n, 32.0, clouds.steps.x == 2);
    n = select(n, 64.0, clouds.steps.x == 1);
    let step_len = (t1 - t0) / n;
    var t = step_len * blue * sqrt(sy) + t0;
    let horizon = s3(min(1.0 / max(clouds.shape.w, 0.0001) * sy, 1.0));
    let haze_k = pw(clouds.haze.x, 1.75) * 0.00005;
    var stride = step_len;
    var empty = 0;
    var coarse = false;
    // Guard: a NaN/inf step would never reach t1 and hang the GPU (vanilla has no guard).
    var guard = 0;
    loop {
        guard += 1;
        if !(t <= t1) || guard > 4096 {
            break;
        }
        let off = d * t;
        let p = d * t + o;
        let rp = length(p);
        let h = saturate((rp - (clouds.ground.x + 2500.0)) * INV_SHELL);
        let s = shape(p, h, horizon);
        if coarse {
            // Empty-space skipping: on a hit, step back one fine step and march finely again.
            if final_density(saturate(s.base), s.dt) > 0.0 {
                t = t - step_len;
                stride = step_len;
                empty = 0;
                coarse = false;
                continue;
            }
        } else {
            let dist = length(off);
            let lod = log2(max((dist - 2500.0) / clouds.haze.w, 0.0) + 1.0);
            var dens = s.base;
            if dens > 0.0 {
                dens = detail(p, h, s, dens, lod);
            }
            let density = final_density(saturate(dens), s.dt);
            if density > 0.0 {
                let x = -light_depth(p, horizon, lod) * clouds.ms.w * LOG2E;
                let beer = exp2(x);
                let amb = pw(1.0 - s.rb * s.cov_h, clouds.haze.z * 10.0);
                var occ = pw(s.floor_c, 2.5) * -0.4 + 0.5;
                let low = min(h * 0.67, 0.08) * 12.5;
                occ = min(max(occ, low * (1.0 - occ) + occ), 1.0);
                let am1 = amb - 1.0;
                occ = occ * (occ * am1 + 1.0);
                let lift = (1.0 - h * 0.67) * (am1 * 0.5 + 1.0) - occ;
                let ambient = pw((night * lift + occ) * clouds.scatter_bc.z, clouds.scatter_bc.w);
                let m = s3(saturate((h * 0.67 - 0.05) * 2.222222));
                let mz = min(max(m * clouds.ms.z, s.base), 1.0) - clouds.ms.z * m;
                var ms = exp2(x * clouds.ms.y) * (saturate(mz / (1.0 - clouds.ms.z * m)) * clouds.ms.x);
                ms *= s3(saturate((s.cov_c * horizon - 0.05) * 6.666667));
                ms *= exp2(s.log_cov_h * 0.25);
                let direct = pw((beer * phase + ms) * clouds.scatter_bc.x, clouds.scatter_bc.y);
                let st = exp2(step_len * -density * LOG2E);
                var dl = direct;
                var al = ambient;
                var hz = a.haze;
                if clouds.steps.x != 2 {
                    let hk = exp2(-(rp - clouds.ground.x) * clouds.haze.y * 0.014426950) * haze_k;
                    let haze = 1.0 - exp2(dist * -hk * LOG2E);
                    dl = direct * (1.0 - haze);
                    al = ambient * (1.0 - haze);
                    hz = (haze - haze * st) * a.tr + a.haze;
                }
                a.dist_sum = dist * a.tr + a.dist_sum;
                a.weight = a.weight + a.tr;
                a.direct = (dl - dl * st) * a.tr + a.direct;
                a.ambient = (al - al * st) * a.tr + a.ambient;
                a.haze = hz;
                a.alpha = (1.0 - st) * (1.0 - a.alpha) + a.alpha;
                a.tr = a.tr * st;
                if a.alpha >= 1.0 {
                    a.alpha = 1.0;
                    break;
                }
                empty = 0;
            } else {
                empty += 1;
                coarse = empty >= 10;
                stride = select(stride, step_len + step_len, coarse);
            }
        }
        t += stride;
    }
    return a;
}

fn cirrus_density(p: vec3<f32>, r0: f32) -> f32 {
    let uv = p.xz * clouds.cirrus.x * 0.2 + clouds.scroll.xy + 0.75;
    let c = textureSampleLevel(cirrus_map, cirrus_sampler, uv, 0.0).x;
    let hc = saturate((length(p) - r0) * 0.004) - 1.0;
    let fade = pw(hc * hc * (hc * 2.0 + 3.0), 1.0 - (saturate(c) * 1.8 - 0.9));
    return clamp(c * c * c, 0.0, 0.5) * fade;
}

fn march_cirrus(o: vec3<f32>, d: vec3<f32>, t0: f32, t1: f32, cos_l: f32, acc: Accum) -> Accum {
    var a = acc;
    let r0 = clouds.ground.x + 15000.0;
    let phase = max(0.96 / pw(1.04 - cos_l * 0.4, 1.5) * PI4, hg(cos_l, clouds.cirrus.w) * PI4);
    let stride = (t1 - t0) * 0.1;
    var p = d * t0 + o;
    for (var i = 0; i < 4; i++) {
        let dens = cirrus_density(p, r0);
        if dens > 0.0 {
            let st = exp2(-(dens + dens) * clouds.cirrus.y * LOG2E);
            let dist = length(p - o);
            var lp = p;
            var od = 0.0;
            for (var j = 1; j <= 4; j++) {
                let s = clouds.light_dir.xyz * f32(j) * 15.0;
                lp += s;
                let ld = cirrus_density(lp, r0);
                od += (ld + ld) * length(s);
            }
            let beer = exp2(-od * clouds.cirrus.z * LOG2E);
            let lit = phase * beer + phase * beer;
            a.direct = a.tr * (lit - lit * st) + a.direct;
            a.ambient = a.tr * (1.0 - st) + a.ambient;
            a.dist_sum = dist * a.tr + a.dist_sum;
            a.weight = a.weight + a.tr;
            a.alpha = (1.0 - st) * (1.0 - a.alpha) + a.alpha;
            a.tr = a.tr * st;
            if a.alpha >= 1.0 {
                a.alpha = 1.0;
                break;
            }
        }
        p += d * stride;
    }
    return a;
}

@compute @workgroup_size(8, 8, 1)
fn march(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= textureDimensions(output)) {
        return;
    }
    let px = vec2<i32>(id.xy);
    let pix = px * clouds.steps.w + clouds.block.xy;
    let uv = vec2<f32>(pix) / clouds.output.xy + 1.0 / clouds.output.xy * 0.5;
    let ndc = uv * 2.0 - 1.0;
    let refl = clouds.steps.x == 1;
    let d = select(view_ray(ndc), octahedral(ndc), refl);
    if !refl && d.y < 0.0 {
        textureStore(output, px, vec4(0.0));
        textureStore(cloud_depth, px, vec4(10000.0));
        return;
    }
    let cos_l = dot(d, clouds.light_dir.xyz);
    let r = clouds.ground.x;
    let o = vec3(clouds.cam_pos.x, r, clouds.cam_pos.z);
    let t_bottom = exit_distance(o, d, r + 2500.0);
    let t_top = exit_distance(o, d, r + 4175.0);
    var a = Accum(0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    // NaN test of the asm: a ray that misses the shell skips the cumulus march.
    if t_bottom == t_bottom && t_top == t_top {
        a = march_cumulus(o, d, t_bottom, t_top, cos_l, id.xy);
    }
    let c0 = exit_distance(o, d, r + 15000.0);
    let c1 = exit_distance(o, d, r + 15250.0);
    a = march_cirrus(o, d, c0, c1, cos_l, a);
    textureStore(output, px, vec4(a.direct, a.ambient, a.haze, a.alpha));
    if !refl {
        let z = a.dist_sum / max(a.weight, 0.00001);
        textureStore(cloud_depth, px, vec4(select(z, 10000.0, z == 0.0)));
    }
}
