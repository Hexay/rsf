// Auto-exposure metering (lighting::metering): 128-bin histogram of log2 scene luminance over
// [-9, 9] of the HDR target before post, as RRP's log histogram pass bins it.

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> bins: array<atomic<u32>, 128>;

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(source);
    if id.x >= size.x || id.y >= size.y {
        return;
    }
    let c = textureLoad(source, vec2<i32>(id.xy), 0).rgb;
    let l = dot(c, vec3(0.2126, 0.7152, 0.0722));
    // Comparison form so NaN/negative texels land in the lowest bin.
    let y = select(1e-6, l, l > 1e-6);
    let t = clamp((log2(y) + 9.0) / 18.0, 0.0, 1.0);
    atomicAdd(&bins[min(u32(t * 127.0), 127u)], 1u);
}
