// Detail layer, height-blended layers and emission of rsf-game's RustSurface extension (our own
// code). Formulas are verified against the client's compiled shaders by tools/shader-oracle.

import rsf_game::rust_surface_bindings::{
    rs, has, smp, tiled, unpack_normal, blend_normals, layer_sample,
    detail_mask, detail_albedo, detail_normal, detail_occlusion,
    emission_map, emission_mask, GREY_LINEAR, COLOR_SPACE_DOUBLE,
    DETAIL_MASK, DETAIL_MASK_UV, DETAIL_UV1, DETAIL_ALBEDO, DETAIL_LERP, DETAIL_NORMAL,
    DETAIL_OCCLUSION, LAYER_HEIGHT, LAYER_ALBEDO, LAYER_MASK, LAYER_NORMAL,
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

// Rust's detail layer at strength k = `_DetailMask`.g (main tiling; Blend 4-Way: detail UV set,
// own tiling, shaped by `detail_weight`) * `_DetailColor`.a. MULX2 scales albedo (and
// metallic/smoothness by its green factor, per overlay amount); LERP blends each term
// `_DetailBlendFlags` selects. `with_normal` false: 4-Way's after-layers pass leaves the normal.
fn apply_detail(s: ptr<function, Surf>, uv: vec2<f32>, uv0: vec2<f32>, uv1: vec2<f32>, with_normal: bool) {
    let raw = select(uv0, uv1, has(DETAIL_UV1));
    var mask = 1.0;
    if has(DETAIL_MASK) {
        mask = smp(detail_mask, select(uv, tiled(raw, rs.detail_mask_st), has(DETAIL_MASK_UV))).g;
    }
    let w = rs.detail_weight;
    let k = min(pow(abs(mask * w.x), w.y), 1.0) * rs.detail_color.w;
    let duv = tiled(raw, rs.detail_st);
    var tex = vec3(GREY_LINEAR);
    if has(DETAIL_ALBEDO) {
        tex = smp(detail_albedo, duv).rgb;
    }
    let col = tex * rs.detail_color.rgb;
    var dn = vec3(0.0, 0.0, 1.0);
    if has(DETAIL_NORMAL) {
        dn = unpack_normal(smp(detail_normal, duv), rs.detail_params.x);
    }
    var docc = 1.0;
    if has(DETAIL_OCCLUSION) {
        docc = mix(1.0, smp(detail_occlusion, duv).g, rs.detail_params.w);
    }
    let n = (*s).normal;
    let kn = select(0.0, k, with_normal);
    if has(DETAIL_LERP) {
        let bits = rs.detail_blend_flags;
        let g = vec4<f32>(vec4<u32>(bits & 1u, bits & 2u, bits & 4u, bits & 8u) != vec4(0u));
        let g16 = f32((bits & 16u) != 0u);
        (*s).albedo = vec4(mix((*s).albedo.rgb, col, k * g.x), (*s).albedo.a);
        (*s).normal = normalize(mix(n, dn, kn * g.y));
        (*s).occlusion = mix((*s).occlusion, docc, k * g.z);
        (*s).metallic = mix((*s).metallic, rs.detail_params.y, k * g.w);
        (*s).smoothness = mix((*s).smoothness, rs.detail_params.z, k * g16);
    } else {
        let f = col * COLOR_SPACE_DOUBLE * k + (1.0 - k);
        (*s).albedo = vec4((*s).albedo.rgb * f, (*s).albedo.a);
        (*s).normal = normalize(mix(n, blend_normals(n, dn), kn));
        (*s).occlusion *= docc * k + (1.0 - k);
        (*s).metallic *= mix(1.0, f.g, rs.detail_params.y);
        (*s).smoothness *= mix(1.0, f.g, rs.detail_params.z);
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
