// rsf-game reflection-probe assembly (our own code; src/probe/assemble.rs): `flip` copies a face
// camera's image into a cube face (cube faces are left-handed: x mirrored), `down` makes the next
// mip as the 2x2 box (bilinear at the corner of four source texels).

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;

struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vertex(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2<f32>(f32(i >> 1u), f32(i & 1u)) * 2.0;
    return Out(vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0), uv);
}

@fragment
fn flip(in: Out) -> @location(0) vec4<f32> {
    return textureSampleLevel(src, smp, vec2(1.0 - in.uv.x, in.uv.y), 0.0);
}

@fragment
fn down(in: Out) -> @location(0) vec4<f32> {
    return textureSampleLevel(src, smp, in.uv, 0.0);
}
