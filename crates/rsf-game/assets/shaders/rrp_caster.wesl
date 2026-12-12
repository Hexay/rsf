// Sun shadow caster vertex stage of RustSurface and the terrain (our own code): bevy's prepass
// vertex shader (skinned under SKINNED, no morph targets) plus, under RSF_CASTER_BIAS (directional shadow views on the RRP
// path, src/rrp/caster.rs), the bias vanilla's ShadowCaster VS applies: the vertex moves in along
// its normal by normalBias x filter size x sin θ and away from the sun by 2 x Light.shadowBias.

import bevy_pbr::{
    prepass::io::{Vertex, VertexOutput, decompress_vertex},
    render::{mesh_functions, mesh_view_bindings::view, skinning, view_transformations::position_world_to_clip},
};

// Light.shadowNormalBias, filter size in texels (High filter: quality 2 + 2), metres.
const NORMAL_BIAS: f32 = 0.4;
const FILTER_TEXELS: f32 = 4.0;
const DEPTH_BIAS_M: f32 = 0.10;

// vertex_index only keeps the struct non-empty without the normal.
struct CasterExtra {
    @builtin(vertex_index) vertex_index: u32,
    @if(RSF_CASTER_BIAS)
    @location(10) normal: vec3<f32>,
}

// The shadow view is the cascade's: light looks down its -Z, ortho half-width 1 / clip_from_view[0][0].
fn caster_bias(p: vec3<f32>, n_world: vec3<f32>) -> vec3<f32> {
    let to_sun = normalize(view.world_from_view[2].xyz);
    let texel = 2.0 / (view.clip_from_view[0][0] * view.viewport.z);
    let n = normalize(n_world);
    let cos_t = dot(n, to_sun);
    let sin_t = sqrt(saturate(1.0 - cos_t * cos_t));
    return p - n * (NORMAL_BIAS * FILTER_TEXELS * texel * sin_t) - to_sun * DEPTH_BIAS_M;
}

@vertex
fn vertex(v: Vertex, extra: CasterExtra) -> VertexOutput {
    var out: VertexOutput;
    let vtx = decompress_vertex(v, v.instance_index);
    let mesh_world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    @if(SKINNED)
    let world_from_local = skinning::skin_model(vtx.joint_indices, vtx.joint_weights, v.instance_index);
    @else
    let world_from_local = mesh_world_from_local;
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(vtx.position, 1.0));
    var p = out.world_position.xyz;
    @if(RSF_CASTER_BIAS && SKINNED)
    p = caster_bias(p, skinning::skin_normals(world_from_local, extra.normal));
    @if(RSF_CASTER_BIAS && !SKINNED)
    p = caster_bias(p, mesh_functions::mesh_normal_local_to_world(extra.normal, v.instance_index));
    out.position = position_world_to_clip(p);
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
        out.unclipped_depth = out.position.z;
        out.position.z = min(out.position.z, 1.0);
    }
    @if(VERTEX_UVS_A)
    out.uv = vtx.uv;
    @if(VERTEX_UVS_B)
    out.uv_b = vtx.uv_b;
    @if(VERTEX_COLORS)
    out.color = vtx.color;
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(v.instance_index, mesh_world_from_local[3]);
    return out;
}
