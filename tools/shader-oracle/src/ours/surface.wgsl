// shader-oracle entry for rsf-game's RustSurface shaders. ours/wgsl.rs replaces the //# markers
// with production code. Outputs the surface as Rust's deferred G-buffer terms, computed the way
// Bevy's PBR consumes rsf-game's inputs:
//   rt0 = (diffuse, occlusion)  rt1 = (F0, smoothness)  rt2 = (Unity world normal, 0)  rt3 = (emission, 0)

struct OracleUniform {
    // Bevy StandardMaterial base_color (linear tint)
    base_color: vec4<f32>,
    // Bevy uv_transform (Unity _MainTex_ST)
    uv_transform: mat3x3<f32>,
    // Bevy-space camera position
    camera: vec4<f32>,
    // x alpha cutoff (< 0: no alpha test), y Bevy reflectance (metallic workflow)
    params: vec4<f32>,
}

@group(1) @binding(0) var<uniform> oracle: OracleUniform;
@group(1) @binding(1) var oracle_sampler: sampler;
@group(1) @binding(2) var base_color_texture: texture_2d<f32>;
// Material properties an --override file asks for with `// props: a, b, ...` (in that order;
// colours linear), so proposals can use values rsf-game's uniform does not carry yet.
@group(1) @binding(3) var<uniform> oracle_props: array<vec4<f32>, 32>;

//#BINDINGS

//#LAYERS

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv0: vec4<f32>,
    @location(4) uv1: vec4<f32>,
    @location(5) uv2: vec4<f32>,
    @location(6) uv3: vec4<f32>,
    @location(7) color: vec4<f32>,
}

// Field names follow rsf-game's RustVertexOutput (rust_surface_io.wesl).
struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) uv_b: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) world_normal: vec3<f32>,
    @location(4) world_tangent: vec4<f32>,
    @location(5) world_position: vec3<f32>,
    @location(6) uv_c: vec2<f32>,
    @location(7) uv_d: vec2<f32>,
}

// Unity -> Bevy as rsf-game/src/convert.rs: z mirrored, tangent w negated.
@vertex
fn vs_main(v: VsIn) -> VertexOutput {
    var o: VertexOutput;
    o.clip = vec4(v.pos.x * 2.0 - 1.0, v.pos.z * 2.0 - 1.0, 0.5, 1.0);
    o.uv = v.uv0.xy;
    o.uv_b = v.uv1.xy;
    o.uv_c = v.uv2.xy;
    o.uv_d = v.uv3.xy;
    o.color = v.color;
    o.world_normal = v.normal * vec3(1.0, 1.0, -1.0);
    o.world_tangent = vec4(v.tangent.xy, -v.tangent.z, -v.tangent.w);
    o.world_position = v.pos * vec3(1.0, 1.0, -1.0);
    return o;
}

struct GBuffer {
    @location(0) rt0: vec4<f32>,
    @location(1) rt1: vec4<f32>,
    @location(2) rt2: vec4<f32>,
    @location(3) rt3: vec4<f32>,
}

@fragment
fn fs_main(in: VertexOutput) -> GBuffer {
    //#SURFACE

    if oracle.params.x >= 0.0 && s.albedo.a < oracle.params.x {
        discard;
    }
    // Bevy's calculate_tbn_mikktspace and rust_surface.wesl's composition.
    let N = normalize(in.world_normal);
    let T = in.world_tangent.xyz;
    let B = in.world_tangent.w * cross(N, T);
    let n = normalize(s.normal.x * T + s.normal.y * B + s.normal.z * N);
    let V = normalize(oracle.camera.xyz - in.world_position);
    let e = emission(uv, uv0, uv1, dot(n, V));

    var diffuse: vec3<f32>;
    var f0: vec3<f32>;
    if has(SPECULAR) {
        diffuse = s.albedo.rgb * (1.0 - max(s.spec.r, max(s.spec.g, s.spec.b)));
        f0 = s.spec;
    } else {
        diffuse = s.albedo.rgb * (1.0 - s.metallic);
        let r = oracle.params.y;
        f0 = mix(vec3(0.16 * r * r), s.albedo.rgb, s.metallic);
    }
    // Rust's foliage layout: RT1 = translucency colour (gbuffer.rs). select, not `if`: on DX12 the
    // conditional `f0 = s.translucency;` was dropped (WARP and NVIDIA alike).
    f0 = select(f0, s.translucency, has2(FOLIAGE));
    var g: GBuffer;
    g.rt0 = vec4(diffuse, s.occlusion * vertex_occlusion);
    g.rt1 = vec4(f0, saturate(s.smoothness));
    g.rt2 = vec4(n * vec3(1.0, 1.0, -1.0), 0.0);
    g.rt3 = vec4(e, 0.0);
    return g;
}
