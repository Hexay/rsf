// rsf-game surface for Rust's materials (our own code, from the bundles' shader metadata,
// verified by tools/shader-oracle). Extends bevy_pbr's StandardMaterial: Bevy supplies tint *
// albedo (with uv_transform), alpha mode and culling; this pass adds Unity's metallic (r, a) /
// specular (rgb, a) maps, scaled normals, occlusion (g), emission, the detail layer,
// height-blended layers on vertex channels, vertex-colour application, reflection occlusion and
// Core/Foliage's translucency. Rust side: src/material/gpu.rs.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{
        alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing,
        calculate_tbn_mikktspace, winding_corrected_front_facing,
    },
    forward_io::FragmentOutput,
    pbr_bindings,
    pbr_types,
};
import rsf_game::rust_surface_bindings::{
    rs, has, has2, smp, unpack_normal, normal_map, mask_map, occlusion_map, translucency_map,
    NORMAL_MAP, MASK_MAP, SPECULAR, OCCLUSION_MAP, OCCLUSION_UV1, DETAIL, PREMULTIPLY,
    FOLIAGE, TRANSLUCENCY_MAP,
};
import rsf_game::rust_surface_layers::{Surf, apply_detail, apply_layers, emission};
import rsf_game::rust_surface_io::{RustVertexOutput, bevy_vertex_output};

@fragment
fn fragment(
    in: RustVertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(bevy_vertex_output(in), is_front);

    var uv0 = vec2(0.0);
    var uv1 = vec2(0.0);
    @if(VERTEX_UVS_A) {
        uv0 = in.uv;
        uv1 = in.uv;
    }
    @if(VERTEX_UVS_B) {
        uv1 = in.uv_b;
    }
    // A missing UV set reads UV0, like a missing UV1.
    var uv2 = uv0;
    var uv3 = uv0;
    @if(RSF_UV2) {
        uv2 = in.uv_c;
    }
    @if(RSF_UV3) {
        uv3 = in.uv_d;
    }
    let uv = (pbr_input.material.uv_transform * vec3(uv0, 1.0)).xy;
    let uv_b = (pbr_input.material.uv_transform * vec3(uv1, 1.0)).xy;
    var vc = vec4(1.0);
    @if(VERTEX_COLORS) {
        vc = in.color;
    }

    var s: Surf;
    // Recomputed so Bevy's vertex-colour multiply doesn't apply; Rust's are masks.
    s.albedo = pbr_bindings::material.base_color * smp(pbr_bindings::base_color_texture, uv);
    s.metallic = rs.metallic;
    s.smoothness = rs.smoothness;
    s.spec = rs.spec_color.rgb;
    s.normal = vec3(0.0, 0.0, 1.0);
    s.occlusion = 1.0;
    s.translucency = rs.translucency.rgb;

    var vertex_occlusion = 1.0;
    if rs.vertex_color_mode == 1u {
        s.albedo = vec4(s.albedo.rgb * mix(vec3(1.0), vc.rgb, rs.misc.x), s.albedo.a);
    } else if rs.vertex_color_mode == 2u {
        vertex_occlusion *= mix(1.0, vc.r, rs.misc.x);
    }
    if rs.vertex_alpha_mode == 1u {
        s.albedo.a *= mix(1.0, vc.a, rs.misc.y);
    } else if rs.vertex_alpha_mode == 2u {
        vertex_occlusion *= mix(1.0, vc.a, rs.misc.y);
    }

    if has(NORMAL_MAP) {
        s.normal = unpack_normal(smp(normal_map, uv), rs.normal_scale);
    }
    if has(MASK_MAP) {
        let m = smp(mask_map, uv);
        if has(SPECULAR) {
            s.spec = m.rgb * rs.spec_color.rgb;
        } else {
            s.metallic *= m.r;
        }
        s.smoothness *= m.a;
    }
    if has(OCCLUSION_MAP) {
        let o = smp(occlusion_map, select(uv, uv_b, has(OCCLUSION_UV1))).g;
        s.occlusion = mix(1.0, o, rs.occlusion_strength);
    }
    // Core/Foliage: smoothness = 1 - `_Roughness` * map.a, translucency = map.rgb * colour.
    if has2(TRANSLUCENCY_MAP) {
        let t = smp(translucency_map, uv);
        s.smoothness = 1.0 - (1.0 - rs.smoothness) * t.a;
        s.translucency *= t.rgb;
    }
    if has(DETAIL) {
        apply_detail(&s, uv, uv0, uv1);
    }
    var uvs = array<vec2<f32>, 4>(uv0, uv1, uv2, uv3);
    apply_layers(&s, vc, uvs);

    @if(VERTEX_TANGENTS) {
        let double_sided = (pbr_input.material.flags & pbr_types::STANDARD_MATERIAL_FLAGS_DOUBLE_SIDED_BIT) != 0u;
        let TBN = calculate_tbn_mikktspace(pbr_input.world_normal, in.world_tangent);
        var n = s.normal;
        if double_sided && !winding_corrected_front_facing(pbr_input.flags, is_front) {
            n = -n;
        }
        pbr_input.N = normalize(n.x * TBN[0] + n.y * TBN[1] + n.z * TBN[2]);
    }

    let n_dot_v = dot(pbr_input.N, pbr_input.V);
    pbr_input.material.emissive = vec4(emission(uv, uv0, uv1, n_dot_v), pbr_input.material.emissive.a);
    if has2(FOLIAGE) {
        pbr_input.material.diffuse_transmission = saturate(dot(s.translucency, vec3(1.0 / 3.0)) * rs.translucency.w);
    }
    pbr_input.diffuse_occlusion *= s.occlusion * vertex_occlusion;
    let R = reflect(-pbr_input.V, pbr_input.N);
    let horizon = saturate(1.0 + rs.misc.w * dot(R, normalize(pbr_input.world_normal)));
    pbr_input.specular_occlusion *= mix(1.0, s.occlusion, rs.misc.z) * horizon * horizon;

    var one_minus_reflectivity: f32;
    if has(SPECULAR) {
        // Unity's specular setup: diffuse loses what the specular colour reflects.
        let reflectivity = max(s.spec.r, max(s.spec.g, s.spec.b));
        one_minus_reflectivity = 1.0 - reflectivity;
        pbr_input.material.base_color = vec4(s.albedo.rgb * one_minus_reflectivity, s.albedo.a);
        pbr_input.material.metallic = 0.0;
        pbr_input.material.reflectance = sqrt(s.spec / 0.16);
    } else {
        one_minus_reflectivity = 0.96 * (1.0 - s.metallic);
        pbr_input.material.base_color = s.albedo;
        pbr_input.material.metallic = s.metallic;
    }
    pbr_input.material.perceptual_roughness = 1.0 - saturate(s.smoothness);

    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color,
    );
    if has(PREMULTIPLY) {
        // Unity's "Transparent": diffuse fades with alpha, reflections stay.
        let a = pbr_input.material.base_color.a;
        pbr_input.material.base_color = vec4(
            pbr_input.material.base_color.rgb * a,
            1.0 - one_minus_reflectivity + a * one_minus_reflectivity,
        );
    }

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
