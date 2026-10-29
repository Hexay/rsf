// rsf-game reflection-probe skybox (our own code): `Time of Day/Skybox` as the probe sees it.
// Its HDR, non-LINEAR variant (TOD_OUTPUT_HDR only; vertex shader s0p0-vs-b3) outputs
// sqrt(scattering) above the horizon and sqrt(GroundColor^Contrast) below; the scattering comes
// from the sky-only cube (src/sky/envmap.rs, same maths without Mie). Rust side:
// src/probe/skybox.rs.

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::view,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> scale: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var sky: texture_cube<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var sky_sampler: sampler;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let d = normalize(in.world_position.xyz - view.world_position);
    var col = textureSampleLevel(sky, sky_sampler, d, 0.0).rgb;
    if d.y < 0.0 {
        col = scale.yzw;
    }
    return vec4(sqrt(max(col, vec3(0.0))) * scale.x * view.exposure, 1.0);
}
