// rsf-game's port of the Rust Render Pipeline's deferred lighting (our own code): one fullscreen
// pass over Rust's G-buffer (rrp_gbuffer) writing the light accumulation = emission + indirect
// (rrp_indirect) + the sun (rrp_direct) into the HDR target. Sun shadows: bevy's cascaded
// directional shadow map (interim for RRP's own cascades). Rust side: src/rrp/lighting.rs.

import bevy_pbr::render::{
    mesh_view_bindings::{view, lights, deferred_prepass_texture},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    shadows::fetch_directional_shadow,
};
import rsf_game::rrp_gbuffer::{unpack_gbuffer, has_gbuffer, gbuffer_normal};
import rsf_game::rrp_bindings::{params, depth_texture};
import rsf_game::rrp_indirect::indirect;
import rsf_game::rrp_direct::directional;

@vertex
fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32(i >> 1u), f32(i & 1u)) * 2.0;
    return vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
}

fn sun_shadow(pos: vec3<f32>, N: vec3<f32>, frag_xy: vec2<f32>) -> f32 {
    if params.sun_color.w < 0.5 || lights.n_directional_lights == 0u
        || (lights.directional_lights[0].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u {
        return 1.0;
    }
    let view_z = dot(vec4(
        view.view_from_world[0].z,
        view.view_from_world[1].z,
        view.view_from_world[2].z,
        view.view_from_world[3].z,
    ), vec4(pos, 1.0));
    return fetch_directional_shadow(0u, vec4(pos, 1.0), N, view_z, frag_xy);
}

@fragment
fn fragment(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let px = vec2<i32>(frag.xy);
    let w = textureLoad(deferred_prepass_texture, px, 0);
    if !has_gbuffer(w) {
        discard;
    }
    let g = unpack_gbuffer(w);
    let depth = textureLoad(depth_texture, px, 0);
    let uv = (frag.xy - view.viewport.xy) / view.viewport.zw;
    let clip = view.world_from_clip * vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    let pos = clip.xyz / clip.w;
    let V = normalize(view.world_position - pos);
    let n_unity = gbuffer_normal(g);
    let N = n_unity * vec3(1.0, 1.0, -1.0);
    let light = params.sun_color.rgb * sun_shadow(pos, N, frag.xy);
    let lit = g.emission + indirect(g, N, n_unity, V) + directional(g, N, V, params.sun_dir.xyz, light);
    return vec4(lit * params.misc.x * view.exposure, 1.0);
}
