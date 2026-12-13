// rsf-game surface for Rust's materials (our own code, from the bundles' shader metadata,
// verified by tools/shader-oracle). Extends bevy_pbr's StandardMaterial: Bevy supplies tint *
// albedo (with uv_transform), alpha mode and culling; this pass adds Unity's metallic (r, a) /
// specular (rgb, a) maps, scaled normals, occlusion (g), emission, the detail layer,
// height-blended layers on vertex channels, vertex-colour application, reflection occlusion and
// Core/Foliage's translucency. Rust side: src/material/gpu.rs. In the deferred prepass
// (PREPASS_PIPELINE, the RRP path) it writes Rust's G-buffer instead of lighting (src/rrp/).

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{
        alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing,
        calculate_tbn_mikktspace, winding_corrected_front_facing,
    },
    pbr_bindings,
    pbr_types,
};
@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::FragmentOutput;
@else
import bevy_pbr::render::forward_io::FragmentOutput;
import rsf_game::rrp_gbuffer::{GBuffer, pack_gbuffer, rt2_standard, rt2_foliage};
import bevy_pbr::render::mesh_view_bindings::view;
import rsf_game::rust_surface_bindings::{
    rs, has, has2, smp, tiled, unpack_normal, normal_map, mask_map, occlusion_map,
    translucency_map, detail_albedo, detail_normal, detail_mask, detail_occlusion,
    detail2_albedo, detail2_normal, detail2_mask, terrain_mask,
    NORMAL_MAP, MASK_MAP, SPECULAR, OCCLUSION_MAP, OCCLUSION_UV1, DETAIL, PREMULTIPLY,
    FOLIAGE, TRANSLUCENCY_MAP, BACK_FLIP, BACK_FLIP_Z, DETAIL_AFTER_LAYERS, TERRAIN_LAYER,
    TERRAIN_MASK_INVERT, DETAIL_UV1_FRAME, XLATE_DRAWN, XLATE_FORWARD_DRAWN,
};
import rsf_game::rust_surface_layers::{
    Surf, apply_detail, apply_layers, emission, primary_detail, secondary_detail, uv1_frame,
    IDENTITY3,
};
import rsf_game::rust_surface_io::{RustVertexOutput, bevy_vertex_output};
import rsf_game::rust_terrain_splat::{Footprint, footprint, has_terrain, terrain_surface};

@fragment
fn fragment(
    in: RustVertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    // The translated vanilla pass writes this surface's G-buffer texels (src/mat_xlate/).
    @if(DEFERRED_PREPASS) {
        if has2(XLATE_DRAWN) {
            discard;
        }
    }
    // The translated vanilla forward pass draws this surface, lit or not.
    if has2(XLATE_FORWARD_DRAWN) {
        discard;
    }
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
    var frame = IDENTITY3;
    @if(VERTEX_TANGENTS) {
        if has2(DETAIL_UV1_FRAME) {
            frame = uv1_frame(in.world_normal, in.world_tangent, in.world_position.xyz, uv1);
        }
    }
    let detail_after = has2(DETAIL_AFTER_LAYERS);
    if has(DETAIL) && !detail_after {
        apply_detail(&s, primary_detail(), detail_albedo, detail_normal, detail_mask,
            detail_occlusion, uv, uv0, uv1, true, frame);
    }
    var uvs = array<vec2<f32>, 4>(uv0, uv1, uv2, uv3);
    apply_layers(&s, vc, uvs);
    if has(DETAIL) && detail_after {
        apply_detail(&s, primary_detail(), detail_albedo, detail_normal, detail_mask,
            detail_occlusion, uv, uv0, uv1, false, IDENTITY3);
    }
    // Gotcha: the secondary detail takes the primary's UV1 frame whatever its own UV set.
    if has2(DETAIL) {
        apply_detail(&s, secondary_detail(), detail2_albedo, detail2_normal, detail2_mask,
            detail2_albedo, uv, uv0, uv1, true, frame);
    }
    // end of surface: tools/shader-oracle splices from `var uv0` to this line (ours/wgsl.rs).
    // Code below it (the terrain meld) is invisible to the oracle's material runs.

    // Back faces of cull-off materials as the G-buffer shaders form them (src/material/surface.rs
    // `BackNormal`). Gotcha: bevy's prepare_world_normal negates the world normal only without
    // VERTEX_TANGENTS, so the tangent frame below is the unflipped one.
    let double_sided = (pbr_input.material.flags & pbr_types::STANDARD_MATERIAL_FLAGS_DOUBLE_SIDED_BIT) != 0u;
    let back = double_sided && !winding_corrected_front_facing(pbr_input.flags, is_front);
    let keep = !has2(BACK_FLIP) && !has2(BACK_FLIP_Z);
    @if(VERTEX_TANGENTS) {
        let TBN = calculate_tbn_mikktspace(pbr_input.world_normal, in.world_tangent);
        var n = s.normal;
        if back && !keep {
            n *= select(vec3(-1.0), vec3(1.0, 1.0, -1.0), has2(BACK_FLIP_Z));
        }
        pbr_input.N = normalize(n.x * TBN[0] + n.y * TBN[1] + n.z * TBN[2]);
    }
    @if(!VERTEX_TANGENTS) {
        if back && keep {
            pbr_input.N = -pbr_input.N;
        }
    }
    let world = in.world_position.xyz;
    let terrain_at = footprint(world, distance(view.world_position, world));
    let mask_uv = tiled(select(uv0, uv1, rs.terrain_dir.w > 0.5), rs.terrain_mask_st);
    let terrain_mask_r = smp(terrain_mask, mask_uv).r;
    if has2(TERRAIN_LAYER) && has_terrain() {
        pbr_input.N = terrain_meld(&s, &vertex_occlusion, pbr_input.N, terrain_at, vc,
            terrain_mask_r);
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
    @if(PREPASS_PIPELINE) {
        out.deferred = surface_gbuffer(pbr_input, s, vertex_occlusion);
        // Class id for `--dump-passes` (tools/fidelity/src/attrib/classes.rs `ID_*`).
        out.deferred_lighting_pass_id = select(select(1u, 3u, has2(FOLIAGE)), 2u, has2(TERRAIN_LAYER));
    }
    @if(!PREPASS_PIPELINE) {
        out.color = apply_pbr_lighting(pbr_input);
        out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    }
    return out;
}

// Rust's G-buffer terms, as its G-buffer shaders write them (tools/shader-oracle proves these
// per material: ours/surface.wgsl). Foliage: RT1 = translucency colour, F0 = 0.16 r^2 = 0.08
// `_Specular` goes into RT2.z.
@if(PREPASS_PIPELINE)
fn surface_gbuffer(p: pbr_types::PbrInput, s: Surf, vertex_occlusion: f32) -> vec4<u32> {
    var g: GBuffer;
    let r = p.material.reflectance.x;
    if has(SPECULAR) {
        g.diffuse = s.albedo.rgb * (1.0 - max(s.spec.r, max(s.spec.g, s.spec.b)));
        g.f0 = s.spec;
    } else {
        g.diffuse = s.albedo.rgb * (1.0 - s.metallic);
        g.f0 = mix(vec3(0.16 * r * r), s.albedo.rgb, s.metallic);
    }
    g.occlusion = s.occlusion * vertex_occlusion;
    g.smoothness = saturate(s.smoothness);
    let n = p.N * vec3(1.0, 1.0, -1.0);
    g.rt2 = rt2_standard(n);
    if has2(FOLIAGE) {
        g.f0 = s.translucency;
        g.rt2 = rt2_foliage(n, 2.0 * r * r);
    }
    g.emission = p.material.emissive.rgb;
    return pack_gbuffer(g);
}

// Terrain Blend's terrain layer (src/material/terrain_layer.rs): w moves the surface to the
// terrain's under the fragment (diffuse albedo to its albedo x (1 - metallic), specular to its
// F0 tinted by metallic, smoothness, occlusion with the vertex occlusion folded in, and the
// normalised mix of the world normals); the client sets `_LayerN_Metallic`
// (docs/archive/il2cpp/terrain-meld.md). `n` and the result are Bevy world normals.
fn terrain_meld(s: ptr<function, Surf>, vertex_occlusion: ptr<function, f32>, n: vec3<f32>,
    f: Footprint, vc: vec4<f32>, mask: f32) -> vec3<f32> {
    let p = rs.terrain_layer;
    // TODO: source 0 (no blend keyword) is a height-above-terrain blend, not ported.
    if p.w < 0.5 {
        return n;
    }
    let t = terrain_surface(f, 0.0);
    let to_unity = vec3(1.0, 1.0, -1.0);
    let k = select(t.height, saturate(dot(n * to_unity, rs.terrain_dir.xyz)), p.z > 0.5);
    var source = vc.a;
    if p.w > 2.5 {
        source = select(mask, 1.0 - mask, has2(TERRAIN_MASK_INVERT));
    } else if p.w > 1.5 {
        source = vc.r;
    }
    let w = min(pow(abs(k * source * p.x), p.y), 1.0);
    (*s).occlusion = mix((*s).occlusion * *vertex_occlusion, t.occlusion, w);
    *vertex_occlusion = 1.0;
    (*s).albedo = vec4(mix((*s).albedo.rgb, t.albedo * (1.0 - t.metallic), w), (*s).albedo.a);
    (*s).spec = mix((*s).spec, mix(vec3(t.f0), t.albedo, t.metallic), w);
    (*s).smoothness = mix((*s).smoothness, t.gloss, w);
    return normalize(mix(n, t.normal * to_unity, w));
}
