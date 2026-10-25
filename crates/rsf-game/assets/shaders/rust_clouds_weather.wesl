// rsf-game volumetric clouds: the 512x512 tiling weather map (r = coverage, g = instability),
// a port of Rust's `CloudWeatherGen` kernels `WeatherGen` (base layer, no radial storm layers)
// and `WeatherGenCirrus` from their disassembly, our own code. Gradient noise hashes 2D cells
// (wrapped to each octave's period) into 3D gradients; Worley noise is three octaves of 3x3x3
// cell searches. Rust side: src/sky/clouds/.

import rsf_game::rust_clouds_common::{Weather, NoiseLayer};

@group(0) @binding(0) var<uniform> weather: Weather;
@group(0) @binding(1) var output: texture_storage_2d<rgba16float, write>;

const MAP_SIZE: f32 = 512.0;
const AMP_DECAY: f32 = 0.5547847151756287;
const TWO_PI_HASH: f32 = 6.283180236816406;
const HASH_SCALE: f32 = 4.656612873077393e-10;
const WRAP_EPS: f32 = 9.999999974752427e-07;
const HASH_X: u32 = 0x5f356491u;
const HASH_Y: u32 = 0xe336beb9u;
const HASH_Z: u32 = 0xa6d23e7fu;

// Cell coordinates are integral floats; the kernel converts with ftoi and multiplies as int.
fn hash3(c: vec3<f32>) -> u32 {
    let u = bitcast<vec3<u32>>(vec3<i32>(c));
    return ((u.y * HASH_Y) ^ (u.x * HASH_X)) ^ (u.z * HASH_Z);
}

fn signed_unit(h: u32, k: u32) -> f32 {
    return f32(h * k) * HASH_SCALE - 1.0;
}

// Cell index modulo the octave's period; values that float error leaves at the period wrap to 0.
fn wrap(c: vec2<f32>, period: vec2<f32>) -> vec2<f32> {
    let m = c - period * floor(c / period);
    return select(m, vec2(0.0), m >= period - vec2(WRAP_EPS));
}

fn gradient(cell: vec2<f32>, offset: vec3<f32>) -> vec3<f32> {
    let h = hash3(vec3(offset.xy + cell, offset.z + 0.0));
    let z = (signed_unit(h, HASH_X) * 0.5 + 0.5) * 2.0 - 1.0;
    let phi = (signed_unit(h, HASH_Y) * 0.5 + 0.5) * TWO_PI_HASH;
    let r = sqrt(1.0 - z * z);
    return vec3(r * cos(phi), r * sin(phi), z);
}

// The z+1 corners reuse the z corners' gradients: only 2D cells are hashed.
fn perlin(p: vec3<f32>, period: vec2<f32>, offset: vec3<f32>) -> f32 {
    let cell = floor(p.xy);
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let g00 = gradient(wrap(cell, period), offset);
    let g10 = gradient(wrap(cell + vec2(1.0, 0.0), period), offset);
    let g01 = gradient(wrap(cell + vec2(0.0, 1.0), period), offset);
    let g11 = gradient(wrap(cell + vec2(1.0, 1.0), period), offset);
    let n000 = dot(g00, f);
    let n100 = dot(g10, f - vec3(1.0, 0.0, 0.0));
    let n010 = dot(g01, f - vec3(0.0, 1.0, 0.0));
    let n110 = dot(g11, f - vec3(1.0, 1.0, 0.0));
    let n001 = dot(g00, f - vec3(0.0, 0.0, 1.0));
    let n101 = dot(g10, f - vec3(1.0, 0.0, 1.0));
    let n011 = dot(g01, f - vec3(0.0, 1.0, 1.0));
    let n111 = dot(g11, f - vec3(1.0, 1.0, 1.0));
    let a = n100 - n000;
    var s = u.x * a + n000;
    s = u.y * (n010 - n000) + s;
    s = u.z * (n001 - n000) + s;
    let uxy = u.y * u.x;
    let uyz = u.z * u.y;
    let uxz = u.x * u.z;
    let b = n000 - n100;
    s = uxy * ((b - n010) + n110) + s;
    s = uyz * (((n000 - n010) - n001) + n011) + s;
    s = uxz * ((b - n001) + n101) + s;
    let c = (((((n010 + a) - n110) + n001) - n101) - n011) + n111;
    return (u.z * uxy) * c + s;
}

fn fbm(uv: vec3<f32>, l: NoiseLayer) -> f32 {
    var freq = vec3(floor(l.p0.zw), 1.0);
    let offset = floor(l.p2.xyz);
    var amp = 1.0;
    var sum = 0.0;
    for (var i = 0; i < i32(l.p1.y); i++) {
        sum = amp * perlin(uv * freq, freq.xy, offset) + sum;
        freq = vec3(freq.xy + freq.xy, freq.z);
        amp *= AMP_DECAY;
    }
    return sum;
}

// floor + (ceiling - floor) * ((n + 1) / 2)^exponent, clamped to [floor, ceiling].
fn remap_perlin(sum: f32, l: NoiseLayer) -> f32 {
    let t = min(max(sum, -1.0), 1.0) + 1.0;
    let pw = min(exp2(log2(t * 0.5) * l.p1.x), 1.0);
    let v = select((l.p0.y - l.p0.x) * pw, 0.0, 0.0 >= t) + l.p0.x;
    return min(max(v, l.p0.x), l.p0.y);
}

fn worley_octave(uv: vec3<f32>, period: vec2<f32>, offset: vec3<f32>) -> f32 {
    let p = uv * vec3(period, 1.0);
    let cell = floor(p.xy);
    let f = fract(p);
    var d = 10000.0;
    for (var i = -1; i <= 1; i++) {
        for (var j = -1; j <= 1; j++) {
            let c = wrap(cell + vec2(f32(i), f32(j)), period);
            let h = hash3(vec3(offset.xy + c, offset.z + 0.0));
            let r = vec3(signed_unit(h, HASH_X), signed_unit(h, HASH_Y), signed_unit(h, HASH_Z));
            let fp = r * 0.5 + vec3(f32(i), f32(j), 0.5);
            for (var k = -1; k <= 1; k++) {
                let dd = f - vec3(fp.x + 0.5, fp.y + 0.5, fp.z + f32(k));
                d = min(d, dot(dd, dd));
            }
        }
    }
    return 1.0 - d;
}

// p0 = floor, ceiling, frequency.xy; p1 = exponent, offset.xyz.
fn worley(uv: vec3<f32>, l: NoiseLayer, saturate_out: bool) -> f32 {
    let freq = floor(l.p0.zw);
    let offset = floor(l.p1.yzw);
    let w1 = worley_octave(uv, freq, offset);
    let w2 = worley_octave(uv, freq * 2.0, offset);
    let w3 = worley_octave(uv, freq * 4.0, offset);
    let v = w3 * 0.125 + (w1 * 0.625 + w2 * 0.25);
    let s = saturate(select(exp2(log2(v) * l.p1.x), v, 0.0 >= v));
    let r = max(s * (l.p0.y - l.p0.x) + l.p0.x, l.p0.x);
    return select(min(r, l.p0.y), saturate(min(r, l.p0.y)), saturate_out);
}

fn map_uv(id: vec3<u32>) -> vec3<f32> {
    return vec3<f32>(id) * (1.0 / MAP_SIZE) + 0.5 / MAP_SIZE;
}

fn store(id: vec3<u32>, coverage: f32, instability: f32) {
    if any(id.xy >= textureDimensions(output)) {
        return;
    }
    // Vanilla's maps are RG16 UNORM render textures: the store clamps to [0, 1].
    let c = saturate(coverage);
    textureStore(output, id.xy, vec4(c, saturate(instability), c, c));
}

@compute @workgroup_size(8, 8, 1)
fn weather_gen(@builtin(global_invocation_id) id: vec3<u32>) {
    let uv = map_uv(id);
    let base = remap_perlin(fbm(uv, weather.coverage_base), weather.coverage_base);
    let detail = remap_perlin(fbm(uv, weather.coverage_detail), weather.coverage_detail);
    let cells = worley(uv, weather.coverage_detail_w, false);
    // smoothstep(-0.25, 0, base), squared into the product.
    let m = min(max(base, -0.25), 0.0) + 0.25;
    let m4 = m * 4.0;
    let mask = (m * -8.0 + 3.0) * (m4 * m4);
    let coverage = (mask * max(cells, 0.0)) * (mask * max(detail, 0.0));
    let instability = remap_perlin(fbm(uv, weather.instability), weather.instability);
    store(id, coverage, instability);
}

@compute @workgroup_size(8, 8, 1)
fn weather_gen_cirrus(@builtin(global_invocation_id) id: vec3<u32>) {
    let uv = map_uv(id);
    let base = remap_perlin(fbm(uv, weather.coverage_base), weather.coverage_base);
    let detail = remap_perlin(fbm(uv, weather.coverage_detail), weather.coverage_detail);
    let cells = worley(uv, weather.coverage_detail_w, true);
    let carved = (1.0 - cells) * detail;
    let coverage = -carved * (1.0 - base) + base;
    let instability = remap_perlin(fbm(uv, weather.instability), weather.instability);
    store(id, coverage, instability);
}
