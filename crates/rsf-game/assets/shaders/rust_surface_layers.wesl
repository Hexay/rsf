// Detail layer and height-blended layers of rsf-game's RustSurface extension (our own code).

import rsf_game::rust_surface_bindings::{
    rs, has, smp, tiled, unpack_normal, blend_normals, layer_sample,
    detail_mask, detail_albedo, detail_normal, detail_metal_gloss, detail_occlusion,
    emission_map, emission_mask, GREY_LINEAR, COLOR_SPACE_DOUBLE,
    DETAIL_MASK, DETAIL_UV1, DETAIL_ALBEDO, DETAIL_LERP, DETAIL_NORMAL, DETAIL_METAL_GLOSS,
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
}

// Rust's detail layer: tinted albedo (MULX2 or LERP), normal, metallic/smoothness overlay and
// occlusion under `_DetailMask` (alpha, which shares the main tiling).
fn apply_detail(s: ptr<function, Surf>, uv: vec2<f32>, uv0: vec2<f32>, uv1: vec2<f32>) {
    var mask = 1.0;
    if has(DETAIL_MASK) {
        mask = smp(detail_mask, uv).a;
    }
    let duv = tiled(select(uv0, uv1, has(DETAIL_UV1)), rs.detail_st);
    var tex = vec3(GREY_LINEAR);
    if has(DETAIL_ALBEDO) {
        tex = smp(detail_albedo, duv).rgb;
    }
    let col = tex * rs.detail_color.rgb;
    if has(DETAIL_LERP) {
        (*s).albedo = vec4(mix((*s).albedo.rgb, col, mask), (*s).albedo.a);
    } else {
        let f = mix(vec3(1.0), col * COLOR_SPACE_DOUBLE, mask);
        (*s).albedo = vec4((*s).albedo.rgb * f, (*s).albedo.a);
    }
    if has(DETAIL_NORMAL) {
        let dn = unpack_normal(smp(detail_normal, duv), rs.detail_params.x);
        (*s).normal = normalize(mix((*s).normal, blend_normals((*s).normal, dn), mask));
    }
    var mg = vec4(1.0);
    if has(DETAIL_METAL_GLOSS) {
        mg = smp(detail_metal_gloss, duv);
    }
    (*s).metallic = mix((*s).metallic, mg.r, mask * rs.detail_params.y);
    (*s).smoothness = mix((*s).smoothness, mg.a, mask * rs.detail_params.z);
    if has(DETAIL_OCCLUSION) {
        (*s).occlusion *= mix(1.0, smp(detail_occlusion, duv).g, mask * rs.detail_params.w);
    }
}

// Approximate height blend: the vertex channel opens the layer, its height map pushes it
// through earlier; factor sharpens, falloff (a power) tightens. TODO: match Rust's curve.
fn apply_layers(s: ptr<function, Surf>, vc: vec4<f32>, uv0: vec2<f32>, uv1: vec2<f32>) {
    for (var i = 0u; i < rs.layer_count; i++) {
        let lp = rs.layer_params[i];
        let lp2 = rs.layer_params2[i];
        let luv = select(uv0, uv1, lp2.w > 0.5);
        let auv = tiled(luv, rs.layer_st[i]);
        var v = vc.a;
        let ch = u32(lp2.z);
        if ch == 0u { v = vc.r; } else if ch == 1u { v = vc.g; } else if ch == 2u { v = vc.b; }
        var h = 0.0;
        if has(LAYER_HEIGHT << i) {
            h = layer_sample(3u, i, tiled(luv, rs.layer_height_st[i])).r;
        }
        if lp2.y > 0.5 {
            h = 1.0 - h;
        }
        let w = pow(saturate(v * (1.0 + h) * lp.w * 0.5), max(lp2.x, 0.001));
        var alb = rs.layer_color[i].rgb * GREY_LINEAR * COLOR_SPACE_DOUBLE;
        if has(LAYER_ALBEDO << i) {
            alb = rs.layer_color[i].rgb * layer_sample(0u, i, auv).rgb;
        }
        (*s).albedo = vec4(mix((*s).albedo.rgb, alb, w), (*s).albedo.a);
        var lm = lp.x;
        var ls = lp.y;
        if has(LAYER_MASK << i) {
            let g = layer_sample(2u, i, auv);
            lm *= g.r;
            ls *= g.a;
        }
        (*s).metallic = mix((*s).metallic, lm, w);
        (*s).smoothness = mix((*s).smoothness, ls, w);
        if has(LAYER_NORMAL << i) {
            let ln = unpack_normal(layer_sample(1u, i, auv), lp.z);
            (*s).normal = normalize(mix((*s).normal, ln, w));
        }
    }
}

// Unity emission: map * colour, Rust's mask and view fresnel (`_EmissionFresnel[Invert]`).
fn emission(uv0: vec2<f32>, uv1: vec2<f32>, n_dot_v: f32) -> vec3<f32> {
    if !has(EMISSION) {
        return vec3(0.0);
    }
    let euv = select(uv0, uv1, has(EMISSION_UV1));
    var e = rs.emission.rgb;
    if has(EMISSION_MAP) {
        e *= smp(emission_map, tiled(euv, rs.emission_st)).rgb;
    }
    if has(EMISSION_MASK) {
        e *= smp(emission_mask, tiled(euv, rs.emission_mask_st)).r;
    }
    if has(EMISSION_FRESNEL) {
        var f = pow(saturate(1.0 - n_dot_v), rs.emission.w);
        if has(EMISSION_FRESNEL_INVERT) {
            f = 1.0 - f;
        }
        e *= f;
    }
    return e;
}
