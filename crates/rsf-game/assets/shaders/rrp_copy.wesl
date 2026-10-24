// Copies bevy's deferred target (which has no COPY_SRC usage) into a copyable Rgba32Uint texture
// for `--dump-passes` (our own code; src/fidelity_mode/passdump/gbuffer_copy.rs).

@group(0) @binding(0) var deferred: texture_2d<u32>;

@vertex
fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32(i >> 1u), f32(i & 1u)) * 2.0;
    return vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
}

@fragment
fn fragment(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<u32> {
    return textureLoad(deferred, vec2<i32>(frag.xy), 0);
}
