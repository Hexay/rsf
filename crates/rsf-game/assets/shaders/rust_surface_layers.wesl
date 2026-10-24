// Detail layer, height-blended layers and emission of rsf-game's RustSurface extension (our own
// code). Formulas are verified against the client's compiled shaders by tools/shader-oracle.

import rsf_game::rust_surface_bindings::{
    rs, has, has2, smp, tiled, unpack_normal, blend_normals, layer_sample,
    emission_map, emission_mask, GREY_LINEAR, COLOR_SPACE_DOUBLE, SPECULAR,
    DETAIL_MASK, DETAIL_MASK_UV, DETAIL_UV1, DETAIL_ALBEDO, DETAIL_LERP, DETAIL_NORMAL,
    DETAIL_OCCLUSION, DETAIL_OCCLUSION_ALPHA, DETAIL2_OCCLUSION_ALPHA,
    LAYER_HEIGHT, LAYER_ALBEDO, LAYER_MASK, LAYER_NORMAL,
    EMISSION, EMISSION_UV1, EMISSION_MAP, EMISSION_MASK, EMISSION_FRESNEL,
    EMISSION_FRESNEL_INVERT,
};

struct Surf {
    albedo: vec4<f32>,
    metallic: f32,
    smoothness: f32,
    spec: vec3<f32>,
    normal: vec3<f32>,
    occlusion: f32,
    // Core/Foliage translucency colour
    translucency: vec3<f32>,
}

fn pick_uv(uvs: array<vec2<f32>, 4>, index: f32) -> vec2<f32> {
    var u = uvs;
    return u[min(u32(index), 3u)];
}

// One detail layer's inputs: the primary (`flags`, detail_*) or Terrain Blend's secondary
// (`flags2`, detail2_*); `bits` carries DETAIL_* at the primary's values.
struct DetailIn {
    bits: u32,
    blend_flags: u32,
    occlusion_alpha: bool,
    color: vec4<f32>,
    st: vec4<f32>,
    // x normal scale, y overlay metallic (specular setup: specular), z overlay smoothness,
    // w occlusion strength
    params: vec4<f32>,
    weight: vec4<f32>,
    mask_st: vec4<f32>,
}

fn primary_detail() -> DetailIn {
    return DetailIn(rs.flags, rs.detail_blend_flags, has2(DETAIL_OCCLUSION_ALPHA), rs.detail_color,
        rs.detail_st, rs.detail_params, rs.detail_weight, rs.detail_mask_st);
}

fn secondary_detail() -> DetailIn {
    let one = vec4(1.0, 1.0, 0.0, 0.0);
    return DetailIn(rs.flags2, rs.detail2_blend_flags, has2(DETAIL2_OCCLUSION_ALPHA),
        rs.detail2_color, rs.detail2_st, rs.detail2_params, one, one);
}

fn on(d: DetailIn, bit: u32) -> bool {
    return (d.bits & bit) != 0u;
}

const IDENTITY3 = mat3x3<f32>(vec3(1.0, 0.0, 0.0), vec3(0.0, 1.0, 0.0), vec3(0.0, 0.0, 1.0));

// Terrain Blend with `_UVSec` 1 (DETAIL_UV1_FRAME): a detail normal map is in UV1's tangent
// frame, built from screen derivatives (T along +u from the position and UV derivatives
// projected off the vertex normal, B = ±N x T); this maps it into the mesh's tangent
// frame (T normalised, B = w N x T) as the G-buffer shader does. Uniform control flow only.
fn uv1_frame(normal: vec3<f32>, tangent: vec4<f32>, pos: vec3<f32>, uv: vec2<f32>) -> mat3x3<f32> {
    let n = normalize(normal);
    let dp1 = dpdx(pos);
    let dp2 = dpdy(pos);
    let duv1 = dpdx(uv);
    let duv2 = dpdy(uv);
    let p1 = dp1 - n * dot(dp1, n);
    let p2 = dp2 - n * dot(dp2, n);
    let det = duv1.x * duv2.y - duv1.y * duv2.x;
    let s = select(1.0, -1.0, det < 0.0);
    let t_raw = s * (duv2.y * p1 - duv1.y * p2);
    let t = select(t_raw, normalize(t_raw), abs(det) > 0.0);
    // Vanilla's sign: screen winding x UV winding (invariant under a render-target Y flip).
    let winding = select(1.0, -1.0, dot(dp2, cross(n, dp1)) < 0.0);
    let b = winding * s * cross(n, t);
    let tm = normalize(tangent.xyz);
    let bm = tangent.w * cross(n, tm);
    let to_mesh = mat3x3<f32>(vec3(tm.x, bm.x, n.x), vec3(tm.y, bm.y, n.y), vec3(tm.z, bm.z, n.z));
    return to_mesh * mat3x3<f32>(t, b, n);
}

// Rust's detail layer at strength k = mask.g (main tiling; Blend 4-Way: detail UV set, own
// tiling, shaped by `weight`) * colour alpha. MULX2 scales albedo (and metallic or specular /
// smoothness by its factor, per overlay amount); LERP blends each term `blend_flags` selects.
// Occlusion: the occlusion map's green (Terrain Blend: the albedo's alpha). `with_normal` false:
// 4-Way's after-layers pass leaves the normal.
fn apply_detail(s: ptr<function, Surf>, d: DetailIn, albedo_t: texture_2d<f32>,
    normal_t: texture_2d<f32>, mask_t: texture_2d<f32>, occlusion_t: texture_2d<f32>,
    uv: vec2<f32>, uv0: vec2<f32>, uv1: vec2<f32>, with_normal: bool, frame: mat3x3<f32>) {
    let raw = select(uv0, uv1, on(d, DETAIL_UV1));
    var mask = 1.0;
    if on(d, DETAIL_MASK) {
        mask = smp(mask_t, select(uv, tiled(raw, d.mask_st), on(d, DETAIL_MASK_UV))).g;
    }
    let k = min(pow(abs(mask * d.weight.x), d.weight.y), 1.0) * d.color.w;
    let duv = tiled(raw, d.st);
    var tex = vec3(GREY_LINEAR);
    if on(d, DETAIL_ALBEDO) {
        tex = smp(albedo_t, duv).rgb;
    }
    let col = tex * d.color.rgb;
    var dn = vec3(0.0, 0.0, 1.0);
    if on(d, DETAIL_NORMAL) {
        dn = frame * unpack_normal(smp(normal_t, duv), d.params.x);
    }
    var docc = 1.0;
    if on(d, DETAIL_OCCLUSION) {
        let o = smp(occlusion_t, duv);
        docc = mix(1.0, select(o.g, o.a, d.occlusion_alpha), d.params.w);
    }
    let n = (*s).normal;
    let kn = select(0.0, k, with_normal);
    if on(d, DETAIL_LERP) {
        let bits = d.blend_flags;
        let g = vec4<f32>(vec4<u32>(bits & 1u, bits & 2u, bits & 4u, bits & 8u) != vec4(0u));
        let g16 = f32((bits & 16u) != 0u);
        (*s).albedo = vec4(mix((*s).albedo.rgb, col, k * g.x), (*s).albedo.a);
        (*s).normal = normalize(mix(n, dn, kn * g.y));
        (*s).occlusion = mix((*s).occlusion, docc, k * g.z);
        (*s).metallic = mix((*s).metallic, d.params.y, k * g.w);
        (*s).spec = select((*s).spec, mix((*s).spec, col * d.params.y, k * g.w), has(SPECULAR));
        (*s).smoothness = mix((*s).smoothness, d.params.z, k * g16);
    } else {
        let f = col * COLOR_SPACE_DOUBLE * k + (1.0 - k);
        (*s).albedo = vec4((*s).albedo.rgb * f, (*s).albedo.a);
        (*s).normal = normalize(mix(n, blend_normals(n, dn), kn));
        (*s).occlusion *= docc * k + (1.0 - k);
        (*s).metallic *= mix(1.0, f.g, d.params.y);
        (*s).spec *= select(vec3(1.0), mix(vec3(1.0), f, d.params.y), has(SPECULAR));
        (*s).smoothness *= mix(1.0, f.g, d.params.z);
    }
}

// Blend Layer / Blend 4-Way: w = min(|v * h * (factor + 1)| ^ falloff, 1), v the vertex channel
// (times layer_color.w), h the height mask's green (0 without a mask: no layer). The layer
// replaces albedo, metallic/smoothness and normal by w.
fn apply_layers(s: ptr<function, Surf>, vc: vec4<f32>, uvs: array<vec2<f32>, 4>) {
    for (var i = 0u; i < rs.layer_count; i++) {
        let lp = rs.layer_params[i];
        let lp2 = rs.layer_params2[i];
        let lp3 = rs.layer_params3[i];
        let auv = tiled(pick_uv(uvs, lp2.w), rs.layer_st[i]);
        let muv = pick_uv(uvs, lp3.y);
        var v = vc.a;
        let ch = u32(lp2.z);
        if ch == 0u { v = vc.r; } else if ch == 1u { v = vc.g; } else if ch == 2u { v = vc.b; }
        v *= rs.layer_color[i].w;
        var hl = 0.0;
        var ha = 0.0;
        if has(LAYER_HEIGHT << i) {
            hl = layer_sample(3u, i, tiled(muv, rs.layer_height_st[i])).g;
            ha = layer_sample(3u, i, muv).a;
        }
        if lp2.y > 0.5 {
            hl = 1.0 - hl;
            ha = 1.0 - ha;
        }
        // TODO: AddLowFreq (mask alpha at the untiled UV) is unverified: no sampled material set it.
        let h = select(hl, saturate(hl * ha + ha), lp3.z > 0.5);
        let w = min(pow(abs(v * h * (lp.w + 1.0)), lp2.x), 1.0);
        var t = vec4(GREY_LINEAR);
        if has(LAYER_ALBEDO << i) {
            t = layer_sample(0u, i, auv);
        }
        let tinted = t.rgb * rs.layer_color[i].rgb;
        // AlbedoTintMask: the tint applies by the albedo map's alpha.
        let alb = select(tinted, mix(t.rgb, tinted, t.a), lp3.x > 0.5);
        (*s).albedo = vec4(mix((*s).albedo.rgb, alb, w), (*s).albedo.a);
        var lm = lp.x;
        var ls = lp.y;
        if has(LAYER_MASK << i) {
            let g = layer_sample(2u, i, auv);
            lm = g.r;
            ls = g.a;
        }
        (*s).metallic = mix((*s).metallic, lm, w);
        (*s).smoothness = mix((*s).smoothness, ls, w);
        var ln = vec3(0.0, 0.0, 1.0);
        if has(LAYER_NORMAL << i) {
            ln = unpack_normal(layer_sample(1u, i, auv), lp.z);
        }
        (*s).normal = mix((*s).normal, ln, w);
        (*s).occlusion += lp3.w * w * (1.0 - (*s).occlusion);
    }
}

// Unity emission: map * colour, Rust's mask (on the main-tiled UV0, whatever the emission UV set)
// and view fresnel min(f ^ power, 1), f = N.V or 1 - N.V when inverted.
fn emission(uv: vec2<f32>, uv0: vec2<f32>, uv1: vec2<f32>, n_dot_v: f32) -> vec3<f32> {
    if !has(EMISSION) {
        return vec3(0.0);
    }
    let euv = select(uv0, uv1, has(EMISSION_UV1));
    var e = rs.emission.rgb;
    if has(EMISSION_MAP) {
        e *= smp(emission_map, tiled(euv, rs.emission_st)).rgb;
    }
    if has(EMISSION_MASK) {
        e *= smp(emission_mask, tiled(uv, rs.emission_mask_st)).r;
    }
    if has(EMISSION_FRESNEL) {
        var f = saturate(n_dot_v);
        if has(EMISSION_FRESNEL_INVERT) {
            f = 1.0 - f;
        }
        e *= min(pow(f, rs.emission.w), 1.0);
    }
    return e;
}
