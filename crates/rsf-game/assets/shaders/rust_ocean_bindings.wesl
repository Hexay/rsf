// rsf-game ocean: bindings and the wave maths shared by the vertex and fragment stages (our
// code, written from the Nature/Water/Ocean disassembly at water.quality 1 (medium: octaves 0
// and 1), water.reflections 0). Rust side: src/water/material.rs. Everything here works in
// Unity world axes: u = (x, z) with z = -Bevy z; heights are Unity y.

struct OceanUniform {
    // xyz octave scales (m), w wave time (s)
    octave: vec4<f32>,
    // xyz _LOD_scale, w terrain size (m)
    lod: vec4<f32>,
    // near0, far0, near1, far1
    amounts: vec4<f32>,
    // deep-water distance / depth attenuation, max foam distance, foam texture scale
    atten: vec4<f32>,
    // shore wave length, steepness, amplitude, speed
    shore0: vec4<f32>,
    // shore wave distance atten, depth atten, breaker depth atten, noise atten
    shore1: vec4<f32>,
    // shore wave noise scale, shallow depth atten, foam trail atten, foam breaker atten
    shore2: vec4<f32>,
    // detail uv scale, detail strengths 1/2, shore foam strength
    detail: vec4<f32>,
    // detail scroll 1 (xz), detail scroll 2 (xz)
    anim: vec4<f32>,
    // shore fade factor, falloff, shore foam depth, ocean level
    fade: vec4<f32>,
    color: vec4<f32>,
    // rgb specular colour, a smoothness
    spec: vec4<f32>,
    // x foam amount, y foam scale
    foam: vec4<f32>,
    foam_color: vec4<f32>,
    base_foam_color: vec4<f32>,
    // Lighting as vanilla's water gets it, Unity radiance: towards the sun (Unity axes), the
    // sun (RRP's _LightColor), the flat ambient (SH band 0 = SH towards +y)
    sun_dir: vec4<f32>,
    sun: vec4<f32>,
    ambient: vec4<f32>,
    // x Unity -> Bevy radiance scale, y log2(128 / sky cube face): Unity's 128 px probe mips
    probe: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> ou: OceanUniform;
// layer = octave; rgb displacement, a Jacobian
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var displacement: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var wave_sampler: sampler;
// dDy/dx, dDy/dz, dDx/dx, dDz/dz
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var slopes: texture_2d_array<f32>;
// xy direction to shore, z signed shore distance (m), w terrain height
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var shore_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var clamp_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var height_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var normals1: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var detail_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(9) var normals2: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(10) var foam_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(11) var ramp_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(12) var ramp_sampler: sampler;
// the sky reflection probe (Bevy axes, Unity radiance)
@group(constants::MATERIAL_BIND_GROUP) @binding(13) var sky_cube: texture_cube<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(14) var sky_sampler: sampler;

const TAU: f32 = 6.283185;

fn unity_xz(p: vec3<f32>) -> vec2<f32> {
    return vec2(p.x, -p.z);
}

fn terrain_uv(u: vec2<f32>) -> vec2<f32> {
    return u / ou.lod.w + 0.5;
}

struct Shore {
    dir: vec2<f32>,
    dist: f32,
    // terrain height relative to the ocean level
    depth: f32,
}

fn shore_at(u: vec2<f32>) -> Shore {
    let s = textureSampleLevel(shore_map, clamp_sampler, terrain_uv(u), 0.0);
    return Shore(s.xy, s.z, s.w - ou.fade.w);
}

// Octave weights: near/far amounts by deep-water factor, faded by camera distance per octave.
// The displacement also fades out over the first 0.2 m of depth.
fn octave_weights(s: Shore, cam_dist: f32, depth_masked: bool) -> vec2<f32> {
    let deep = saturate(s.dist / ou.atten.x) * saturate(abs(s.depth) / ou.atten.y);
    let lod = min(ou.lod.xy * ou.octave.xy / max(cam_dist, 1e-3), vec2(1.0));
    var w = vec2(mix(ou.amounts.x, ou.amounts.y, deep), mix(ou.amounts.z, ou.amounts.w, deep)) * lod;
    if depth_masked {
        w *= min(abs(s.depth) * 5.0, 1.0);
    }
    return w;
}

fn wave_sample(tex: texture_2d_array<f32>, u: vec2<f32>, w: vec2<f32>) -> vec4<f32> {
    let a = textureSampleLevel(tex, wave_sampler, u / ou.octave.x, 0, 0.0);
    let b = textureSampleLevel(tex, wave_sampler, u / ou.octave.y, 1, 0.0);
    return a * w.x + b * w.y;
}

struct ShoreWave {
    // envelope without the amplitude, with it, breaker factor, phase
    env: f32,
    amp: f32,
    breaker: f32,
    phase: f32,
}

// Breaking waves rolling up the beach along the shore direction; zero outside their band.
fn shore_wave(u: vec2<f32>, s: Shore) -> ShoreWave {
    let len = ou.shore0.x;
    let t = ou.octave.w;
    if s.dist < -len || s.dist > ou.shore1.x - 0.1 {
        return ShoreWave(0.0, 0.0, 0.0, 0.0);
    }
    let phase0 = s.dist / len * TAU;
    let half_band = ou.shore1.x * 0.5;
    let dist_fade = 1.0 - saturate(max(s.dist - half_band, 0.0) / half_band);
    let wt = TAU / len * ou.shore0.w * t;
    let group = cos((phase0 + 0.5 * wt) * 0.370370) * 0.5 + 0.5;
    let n = sin(u * 0.5 / ou.shore2.x + t * vec2(0.3, 0.4));
    let nn = n.x * n.y;
    let noise = saturate(ou.shore1.w * (1.0 - nn) + nn);
    let depth_fade = saturate((len * ou.shore1.y + s.depth) * ou.shore1.y);
    let shallow = saturate(-min(s.depth, 0.0) / ou.shore2.y);
    let env = dist_fade * group * depth_fade * noise * shallow;
    let amp = env * ou.shore0.z;
    let breaker = saturate((abs(s.depth) + 2.0 * amp * ou.shore1.z) / ou.shore0.z);
    return ShoreWave(env, amp, breaker, phase0 + wt);
}

fn shore_displacement(w: ShoreWave, dir: vec2<f32>) -> vec3<f32> {
    let sn = sin(w.phase);
    let cs = cos(w.phase);
    var h = -dir * cs * ou.shore0.y * w.amp + 2.0 * dir * sn * w.amp * w.breaker;
    let f = fract((w.phase + 0.15708) / TAU);
    let pulse = min(f * 10.0, 1.0) - saturate(f * 10.0 - 1.0);
    h += dir * 0.5 * w.amp * w.breaker * pulse;
    return vec3(h.x, (sn + 1.2) * w.amp, h.y);
}

fn shore_wave_foam(w: ShoreWave) -> f32 {
    let f = fract(w.phase / TAU);
    let a = w.env * w.breaker;
    let rise = min(f * 10.0, 1.0);
    let trail = (rise - min(f * 1.1, 1.0)) * a;
    let crest = (rise - saturate(f * 10.0 - 1.0)) * a * ou.shore2.w;
    return saturate(trail * ou.shore2.z + crest);
}
