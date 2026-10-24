// rsf-game terrain (our own code, checked against Rust/Standard Terrain's G-buffer pass by
// `shader-oracle reference`). Extends bevy_pbr's StandardMaterial, whose base texture is the
// alpha (holes) map; the splat maths is rust_terrain_splat.wesl. Rust side:
// src/terrain/material.rs. In the deferred prepass (PREPASS_PIPELINE, the RRP path) it writes
// Rust's G-buffer instead, standard layout (src/rrp/).

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
};
import bevy_pbr::render::mesh_view_bindings::view;
@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{VertexOutput, FragmentOutput};
@else
import bevy_pbr::render::forward_io::{VertexOutput, FragmentOutput};
import rsf_game::rrp_gbuffer::{GBuffer, pack_gbuffer, rt2_standard};
import rsf_game::rust_terrain_splat::{footprint, terrain_surface};

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let f = footprint(in.world_position.xyz, distance(view.world_position, in.world_position.xyz));
    let t = terrain_surface(f, 0.01);
    pbr_input.N = t.normal * vec3(1.0, 1.0, -1.0);

    pbr_input.material.base_color = vec4(t.albedo, pbr_input.material.base_color.a);
    pbr_input.material.metallic = t.metallic;
    pbr_input.material.perceptual_roughness = 1.0 - saturate(t.gloss);
    pbr_input.diffuse_occlusion *= t.occlusion;
    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color,
    );
    var out: FragmentOutput;
    @if(PREPASS_PIPELINE) {
        var g: GBuffer;
        g.f0 = mix(vec3(t.f0), t.albedo, t.metallic);
        // Unity's energy conservation: diffuse loses the brightest F0 channel.
        let spec_max = max(g.f0.r, max(g.f0.g, g.f0.b));
        g.diffuse = t.albedo * (1.0 - t.metallic) * (1.0 - spec_max);
        g.occlusion = t.occlusion;
        g.smoothness = saturate(t.gloss);
        g.rt2 = rt2_standard(t.normal);
        g.emission = vec3(0.0);
        out.deferred = pack_gbuffer(g);
        // Class id for `--dump-passes` (tools/fidelity/src/attrib/classes.rs `ID_*`).
        out.deferred_lighting_pass_id = 4u;
    }
    @if(!PREPASS_PIPELINE) {
        out.color = apply_pbr_lighting(pbr_input);
        out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    }
    return out;
}
