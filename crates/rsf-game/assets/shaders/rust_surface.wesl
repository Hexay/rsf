// rsf-game bring-up surface for Rust's materials (our own code, written from the bundles' shader
// metadata). Extends bevy_pbr's StandardMaterial: Bevy supplies tint * albedo (with
// uv_transform), alpha mode and culling; this pass adds Unity's metallic (r, a) / specular
// (rgb, a) maps, scaled normals, occlusion (g), emission, the detail layer, height-blended layers
// on vertex channels, vertex-colour application and reflection occlusion. Rust side:
// src/material/gpu.rs.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{
        alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing,
        calculate_tbn_mikktspace, winding_corrected_front_facing,
    },
    forward_io::{VertexOutput, FragmentOutput},
    pbr_bindings,
    pbr_types,
};
import rsf_game::rust_surface_bindings::{
    rs, has, smp, unpack_normal, normal_map, mask_map, occlusion_map,
    NORMAL_MAP, MASK_MAP, SPECULAR, OCCLUSION_MAP, OCCLUSION_UV1, DETAIL, PREMULTIPLY,
};
import rsf_game::rust_surface_layers::{Surf, apply_detail, apply_layers, emission};

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    var uv0 = vec2(0.0);
    var uv1 = vec2(0.0);
    @if(VERTEX_UVS_A) {
        uv0 = in.uv;
        uv1 = in.uv;
    }
    @if(VERTEX_UVS_B) {
        uv1 = in.uv_b;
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
            s.spec = m.rgb;
        } else {
            s.metallic *= m.r;
        }
        s.smoothness *= m.a;
    }
    if has(OCCLUSION_MAP) {
        let o = smp(occlusion_map, select(uv, uv_b, has(OCCLUSION_UV1))).g;
        s.occlusion = mix(1.0, o, rs.occlusion_strength);
    }
    if has(DETAIL) {
        apply_detail(&s, uv, uv0, uv1);
    }
    apply_layers(&s, vc, uv0, uv1);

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
    pbr_input.material.emissive = vec4(emission(uv0, uv1, n_dot_v), pbr_input.material.emissive.a);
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
