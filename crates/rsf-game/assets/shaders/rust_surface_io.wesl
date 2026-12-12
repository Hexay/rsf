// Vertex stage of rsf-game's RustSurface extension (our own code): Bevy's mesh vertex shader
// (skinned under SKINNED, no morph targets) plus Unity UV2/UV3, which Bevy's VertexOutput has
// no slots for. `src/material/vertex.rs` adds the attributes and the RSF_UV2/RSF_UV3 defs. Also
// the deferred (G-buffer) prepass's vertex stage: PREPASS_PIPELINE picks Bevy's prepass layout.

import bevy_pbr::render::{
    mesh_functions,
    skinning,
    view_transformations::position_world_to_clip,
};
@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@else
import bevy_pbr::render::forward_io::{Vertex, VertexOutput, decompress_vertex};

// vertex_index only keeps the struct non-empty without UV2/UV3.
struct ExtraUvs {
    @builtin(vertex_index) vertex_index: u32,
    @if(RSF_UV2)
    @location(8) uv_c: vec2<f32>,
    @if(RSF_UV3)
    @location(9) uv_d: vec2<f32>,
}

struct RustVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @if(VERTEX_UVS_A)
    @location(2) uv: vec2<f32>,
    @if(VERTEX_UVS_B)
    @location(3) uv_b: vec2<f32>,
    @if(VERTEX_TANGENTS)
    @location(4) world_tangent: vec4<f32>,
    @if(VERTEX_COLORS)
    @location(5) color: vec4<f32>,
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    @location(6) @interpolate(flat) instance_index: u32,
    @if(VISIBILITY_RANGE_DITHER)
    @location(7) @interpolate(flat) visibility_range_dither: i32,
    @if(RSF_UV2)
    @location(8) uv_c: vec2<f32>,
    @if(RSF_UV3)
    @location(9) uv_d: vec2<f32>,
}

@vertex
fn vertex(v: Vertex, extra: ExtraUvs) -> RustVertexOutput {
    var out: RustVertexOutput;
    let vtx = decompress_vertex(v, v.instance_index);
    let mesh_world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    @if(SKINNED)
    let world_from_local = skinning::skin_model(vtx.joint_indices, vtx.joint_weights, v.instance_index);
    @else
    let world_from_local = mesh_world_from_local;
    @if(VERTEX_NORMALS && SKINNED && (NORMAL_PREPASS_OR_DEFERRED_PREPASS || !PREPASS_PIPELINE))
    out.world_normal = skinning::skin_normals(world_from_local, vtx.normal);
    @if(VERTEX_NORMALS && !SKINNED && (NORMAL_PREPASS_OR_DEFERRED_PREPASS || !PREPASS_PIPELINE))
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vtx.normal, v.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(vtx.position, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
    @if(VERTEX_UVS_A)
    out.uv = vtx.uv;
    @if(VERTEX_UVS_B)
    out.uv_b = vtx.uv_b;
    @if(VERTEX_TANGENTS && (NORMAL_PREPASS_OR_DEFERRED_PREPASS || !PREPASS_PIPELINE))
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, vtx.tangent, v.instance_index);
    @if(VERTEX_COLORS)
    out.color = vtx.color;
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(v.instance_index, mesh_world_from_local[3]);
    @if(RSF_UV2)
    out.uv_c = extra.uv_c;
    @if(RSF_UV3)
    out.uv_d = extra.uv_d;
    return out;
}

// What bevy_pbr's fragment functions take.
fn bevy_vertex_output(in: RustVertexOutput) -> VertexOutput {
    var out: VertexOutput;
    out.position = in.position;
    out.world_position = in.world_position;
    @if(NORMAL_PREPASS_OR_DEFERRED_PREPASS || !PREPASS_PIPELINE)
    out.world_normal = in.world_normal;
    @if(VERTEX_UVS_A)
    out.uv = in.uv;
    @if(VERTEX_UVS_B)
    out.uv_b = in.uv_b;
    @if(VERTEX_TANGENTS && (NORMAL_PREPASS_OR_DEFERRED_PREPASS || !PREPASS_PIPELINE))
    out.world_tangent = in.world_tangent;
    @if(VERTEX_COLORS)
    out.color = in.color;
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = in.instance_index;
    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = in.visibility_range_dither;
    return out;
}
