// rsf-game volumetric clouds (our own code): port of CloudWeatherGen's WeatherLerp kernel, the
// previous and target weather maps faded by Climate's WeatherStateBlend. Coverage and
// instability in xy, coverage repeated in zw, as the kernel stores it.

struct Lerp {
    // x _LerpT
    t: vec4<f32>,
}

@group(0) @binding(0) var<uniform> lerp: Lerp;
@group(0) @binding(1) var source_map: texture_2d<f32>;
@group(0) @binding(2) var target_map: texture_2d<f32>;
@group(0) @binding(3) var output: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8, 1)
fn weather_lerp(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(output);
    if id.x >= size.x || id.y >= size.y {
        return;
    }
    let a = textureLoad(source_map, id.xy, 0).xy;
    let b = textureLoad(target_map, id.xy, 0).xy;
    let v = mix(a, b, lerp.t.x);
    textureStore(output, id.xy, vec4(v, v.x, v.x));
}
