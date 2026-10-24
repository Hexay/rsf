// The terrain's surface at a world position (our own code, from the client's TerrainConfig and
// terrain material data and the disassembly of Rust/Standard Terrain's G-buffer pass): shared by
// the terrain material (rust_terrain.wesl) and Terrain Blend meshes (rust_surface.wesl), which
// both bind the terrain at 130..138 (src/terrain/binding.rs).
//
// Array packing: albedo rgb + normal x in a; normal array r gloss, g height, b occlusion,
// a normal y (both BC3 sRGB; alpha stays linear). Control weights are divided by their L2
// norm. Layer UVs are metres from the terrain's corner / tiling, and each array is sampled at
// uv and uv * UVMIX multiplier, mixed by saturate((eye distance - start) / distance). Layers
// composite in order onto the fallback: hm = min(((factor + 1) * w * h)^falloff, 1). Per layer,
// tint = biome-weighted colour, and an overlay coat (biome-weighted colour/params) covers low
// areas: m = min(((1 - h) * strength * (blend + 1))^falloff, 1), taking F0 to 0.04. The normal
// is the layer normal in the frame of the map's normal texture (`Terrain_Normal`).

struct TerrainUniform {
    // x 1/tiling, y blend factor, z blend falloff, w smoothness multiplier
    layer: array<vec4<f32>, 8>,
    // x UV-mix multiplier, y start (m), z 1/distance, w metallic
    uvmix: array<vec4<f32>, 8>,
    // x F0 (SpecularReflectivity * 0.08)
    f0: array<vec4<f32>, 8>,
    tint: array<vec4<f32>, 40>,
    overlay: array<vec4<f32>, 40>,
    // x smoothness, y normal intensity, z blend factor, w blend falloff
    overlay_params: array<vec4<f32>, 40>,
    // rgb albedo, a smoothness
    fallback: vec4<f32>,
    // x arrays bound, y slices, z half the map size (0: no terrain), w fallback metallic
    misc: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(130) var<storage, read> tu: TerrainUniform;
@group(constants::MATERIAL_BIND_GROUP) @binding(131) var control0: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(132) var map_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(133) var control1: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(134) var biome_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(135) var albedo_array: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(136) var array_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(137) var normal_array: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(138) var normal_tex: texture_2d<f32>;

struct Layer {
    albedo: vec3<f32>,
    // tangent-space normal xy in 0..1
    normal: vec2<f32>,
    gloss: f32,
    occlusion: f32,
    height: f32,
    f0: f32,
}

fn blend_pow(x: f32, falloff: f32) -> f32 {
    return min(pow(max(x, 0.0), falloff), 1.0);
}

// Biome weights: arid, temperate, tundra, arctic from the biome map; jungle is the rest.
struct Biomes {
    w: vec4<f32>,
    jungle: f32,
}

fn entry(table: u32, k: u32) -> vec4<f32> {
    if table == 0u {
        return tu.tint[k];
    }
    if table == 1u {
        return tu.overlay[k];
    }
    return tu.overlay_params[k];
}

fn biome_mix(table: u32, layer: u32, b: Biomes) -> vec4<f32> {
    let k = layer * 5u;
    return entry(table, k) * b.w.x + entry(table, k + 1u) * b.w.y + entry(table, k + 2u) * b.w.z
        + entry(table, k + 3u) * b.w.w + entry(table, k + 4u) * b.jungle;
}

struct Footprint {
    // metres from the terrain's corner (Unity xz), and their screen derivatives
    xz: vec2<f32>,
    dx: vec2<f32>,
    dy: vec2<f32>,
    eye_distance: f32,
}

// Footprint of a Bevy world position; derivatives must be taken in uniform control flow.
fn footprint(world: vec3<f32>, eye_distance: f32) -> Footprint {
    var f: Footprint;
    f.xz = vec2(world.x, -world.z) + tu.misc.z;
    f.dx = dpdx(f.xz);
    f.dy = dpdy(f.xz);
    f.eye_distance = eye_distance;
    return f;
}

fn has_terrain() -> bool {
    return tu.misc.z > 0.0;
}

fn sample_map(t: texture_2d<f32>, f: Footprint) -> vec4<f32> {
    let s = 0.5 / tu.misc.z;
    return textureSampleGrad(t, map_sampler, f.xz * s, f.dx * s, f.dy * s);
}

fn sample_array(arr: texture_2d_array<f32>, i: u32, f: Footprint, s: f32) -> vec4<f32> {
    let m = tu.uvmix[i];
    let near = textureSampleGrad(arr, array_sampler, f.xz * s, i, f.dx * s, f.dy * s);
    let s2 = s * m.x;
    let far = textureSampleGrad(arr, array_sampler, f.xz * s2, i, f.dx * s2, f.dy * s2);
    return mix(near, far, saturate((f.eye_distance - m.y) * m.z));
}

fn sample_layer(i: u32, f: Footprint, b: Biomes) -> Layer {
    var l: Layer;
    let tint = biome_mix(0u, i, b).rgb;
    l.f0 = tu.f0[i].x;
    if tu.misc.x < 0.5 {
        l.albedo = tint * 0.25;
        l.normal = vec2(0.5);
        l.gloss = 0.0;
        l.occlusion = 1.0;
        l.height = 0.5;
        return l;
    }
    let s = tu.layer[i].x;
    let a = sample_array(albedo_array, i, f, s);
    let n = sample_array(normal_array, i, f, s);
    l.albedo = tint * a.rgb;
    l.normal = vec2(a.a, n.a);
    l.gloss = n.r * tu.layer[i].w;
    l.occlusion = n.b;
    l.height = n.g;
    let oc = biome_mix(1u, i, b);
    let op = biome_mix(2u, i, b);
    let m = blend_pow((1.0 - l.height) * oc.a * (op.z + 1.0), op.w);
    l.albedo = mix(l.albedo, oc.rgb, m);
    l.gloss = mix(l.gloss, op.x, m);
    l.normal = mix(l.normal, (l.normal - 0.5) * op.y + 0.5, m);
    l.f0 = mix(l.f0, 0.04, m);
    return l;
}

// Unity-space normal: the layer's tangent-space xy in the frame of the map normal `n`
// (tangent (n.y, -n.x, 0), bitangent (-n.x n.z, -n.y n.z, n.x² + n.y²), unnormalised as vanilla).
fn terrain_normal(n: vec3<f32>, nxy: vec2<f32>) -> vec3<f32> {
    let xy = nxy * 2.0 - 1.0;
    let z = sqrt(1.0 - min(dot(xy, xy), 1.0));
    let t = vec3(n.y, -n.x, 0.0);
    let bt = vec3(-n.x * n.z, -n.y * n.z, n.x * n.x + n.y * n.y);
    return normalize(t * xy.x + bt * xy.y + n * z);
}

struct TerrainSurface {
    albedo: vec3<f32>,
    // Unity world space
    normal: vec3<f32>,
    gloss: f32,
    occlusion: f32,
    metallic: f32,
    f0: f32,
    // composite splat height (1 where no layer covers)
    height: f32,
}

// Layers with a normalised control weight at or below `min_weight` are skipped (Terrain.v3
// 0.01, Terrain Blend 0).
fn terrain_surface(f: Footprint, min_weight: f32) -> TerrainSurface {
    let c0 = sample_map(control0, f);
    let c1 = sample_map(control1, f);
    let norm = sqrt(dot(c0, c0) + dot(c1, c1));
    let inv = select(1.0, 1.0 / norm, norm > 1e-5);
    var w = array<f32, 8>(c0.r, c0.g, c0.b, c0.a, c1.r, c1.g, c1.b, c1.a);
    let bt = sample_map(biome_map, f);
    let b = Biomes(bt, max(1.0 - dot(bt, vec4(1.0)), 0.0));
    let nt = sample_map(normal_tex, f);
    let nx = nt.a * 2.0 - 1.0;
    let nz = nt.g * 2.0 - 1.0;
    let n_map = vec3(nx, sqrt(1.0 - min(nx * nx + nz * nz, 1.0)), nz);

    var t: TerrainSurface;
    t.albedo = tu.fallback.rgb;
    var nxy = vec2(0.5);
    t.gloss = tu.fallback.a;
    t.occlusion = 1.0;
    t.metallic = tu.misc.w;
    t.f0 = 0.04;
    t.height = 1.0;
    for (var i = 0u; i < 8u; i++) {
        let wi = w[i] * inv;
        if wi <= min_weight {
            continue;
        }
        let l = sample_layer(i, f, b);
        let hm = blend_pow((tu.layer[i].y + 1.0) * wi * l.height, tu.layer[i].z);
        t.albedo = mix(t.albedo, l.albedo, hm);
        nxy = mix(nxy, l.normal, hm);
        t.gloss = mix(t.gloss, l.gloss, hm);
        t.occlusion = mix(t.occlusion, l.occlusion, hm);
        t.metallic = mix(t.metallic, tu.uvmix[i].w, hm);
        t.f0 = mix(t.f0, l.f0, hm);
        t.height = mix(t.height, l.height, hm);
    }
    t.normal = terrain_normal(n_map, nxy);
    return t;
}
