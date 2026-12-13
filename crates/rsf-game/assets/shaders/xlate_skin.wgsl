// Skinning before the draw, for translated passes: vanilla's vertex stages read finished
// streams. Layouts: crates/rsf-game/src/mat_xlate/skin/streams.rs.
// docs/client/MATERIALS-XLATE.md § Skinned.

struct BindVertex {
    position: vec4<f32>,
    normal: vec4<f32>,
    tangent: vec4<f32>,
    joints: vec4<u32>,
    weights: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> bind_pose: array<BindVertex>;
@group(0) @binding(1) var<storage, read> joints: array<mat4x4<f32>>;
@group(0) @binding(2) var<storage, read_write> skinned: array<f32>;

// Floats per output vertex; position, normal and tangent lead it.
const STRIDE: u32 = 22u;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&bind_pose) {
        return;
    }
    let v = bind_pose[i];
    let m = v.weights.x * joints[v.joints.x] + v.weights.y * joints[v.joints.y]
        + v.weights.z * joints[v.joints.z] + v.weights.w * joints[v.joints.w];
    let p = m * vec4(v.position.xyz, 1.0);
    let n = m * vec4(v.normal.xyz, 0.0);
    let t = m * vec4(v.tangent.xyz, 0.0);
    let o = i * STRIDE;
    skinned[o] = p.x;
    skinned[o + 1u] = p.y;
    skinned[o + 2u] = p.z;
    skinned[o + 3u] = n.x;
    skinned[o + 4u] = n.y;
    skinned[o + 5u] = n.z;
    skinned[o + 6u] = t.x;
    skinned[o + 7u] = t.y;
    skinned[o + 8u] = t.z;
    skinned[o + 9u] = v.tangent.w;
}
