// rsf-game volumetric clouds: port of Rust's CloudUpscale compute kernel from its disassembly (our
// own code; docs/archive/il2cpp/clouds-upscale-kernel.md). Per full-res texel: the texel marched this
// frame (block offset), the first frame and fast motion take the fresh low-res sample; the rest
// take last frame's image at the uv reprojected through this block's cloud depth. A select, not
// a blend. Rust side: src/sky/clouds/render/.

struct Upscale {
    // _ReprojectionMatrix: last frame's GPU view-projection
    reprojection: mat4x4<f32>,
    // _CamProjInv: inverse GPU projection (view space, no translation)
    cam_proj_inv: mat4x4<f32>,
    // _CamInvViewMatrix: camera -> world
    cam_inv_view: mat4x4<f32>,
    // _OutputImageSize.xy
    size: vec4<f32>,
    // _SizeDivisor, _CurrBlockOffsetX, _CurrBlockOffsetY, _FirstFrame
    block: vec4<i32>,
}

@group(0) @binding(0) var<uniform> u: Upscale;
@group(0) @binding(1) var cloud_depth: texture_2d<f32>;
@group(0) @binding(2) var prev_image: texture_2d<f32>;
@group(0) @binding(3) var low_res: texture_2d<f32>;
@group(0) @binding(4) var linear_clamp: sampler;
@group(0) @binding(5) var output: texture_storage_2d<rgba16float, write>;

// Point sampler, clamped, at `uv` (vanilla's inline point-clamp state).
fn point_load(t: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> {
    let dims = vec2<i32>(textureDimensions(t));
    let texel = clamp(vec2<i32>(floor(uv * vec2<f32>(dims))), vec2(0), dims - 1);
    return textureLoad(t, texel, 0);
}

@compute @workgroup_size(8, 8, 1)
fn upscale(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = u.size.xy;
    if any(vec2<f32>(id.xy) >= size) {
        return;
    }
    let p = vec2<f32>(id.xy);
    let inv1 = 1.0 / (size - 1.0);
    let uv = p / size + 0.5 * inv1;
    let div = f32(u.block.x);
    let block = vec2<i32>(p - floor(p / div) * div);

    let n = uv * 2.0 - 1.0;
    let m = u.cam_proj_inv;
    let a = m[0] * n.x + m[1] * -n.y;
    let far_h = a + m[3];
    let near_h = a + m[2] + m[3];
    let dir = normalize(far_h.xyz / far_h.w - near_h.xyz / near_h.w);
    let depth = point_load(cloud_depth, uv).x;
    let v = u.cam_inv_view;
    let world = v[0].xyz * (dir.x * depth) + v[1].xyz * (dir.y * depth) + v[2].xyz * (dir.z * depth) + v[3].xyz;
    let clip = u.reprojection * vec4(world, 1.0);
    let prev_uv = vec2(clip.x, -clip.y) / clip.w * 0.5 + 0.5;
    let motion = length(prev_uv - p * inv1);

    let reuse = any(block != u.block.yz) && u.block.w == 0 && motion <= 0.15;
    var out: vec4<f32>;
    if !reuse {
        out = point_load(low_res, uv);
    } else if any(prev_uv <= vec2(0.0)) || any(prev_uv >= vec2(1.0)) {
        out = textureSampleLevel(low_res, linear_clamp, uv, 0.0);
    } else {
        out = textureSampleLevel(prev_image, linear_clamp, prev_uv, 0.0);
    }
    textureStore(output, id.xy, out);
}
