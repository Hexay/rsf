// rsf-game sky dome (our own code): the per-pixel sky of Rust's `Hidden/Time of Day/Scattering`
// pass (TOD's scattering with the GPU-side differences) plus the sun disc, written from the TOD
// C# model and the pass's disassembly. src/sky/scatter.rs is the same maths; keep both in step.
// Output is linear radiance in Unity units scaled by `params.z` (lighting::UNITY_TO_BEVY).
// Rust side: src/sky/dome.rs.

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::view,
};
import rsf_game::rust_clouds_composite::{CloudComposite, TodLight, clouds_over_sky};

struct SkyUniform {
    beta_mie: vec4<f32>,
    k_sun: vec4<f32>,
    k_4pi: vec4<f32>,
    // Unity-space unit vectors
    sun_dir: vec4<f32>,
    moon_dir: vec4<f32>,
    sun_sky: vec4<f32>,
    moon_sky: vec4<f32>,
    // rgb halo colour, w halo exponent
    moon_halo: vec4<f32>,
    // rgb ground (ambient) colour
    ground: vec4<f32>,
    // rgb fog colour, w fogginess
    fog: vec4<f32>,
    // x brightness, y contrast, z output scale
    params: vec4<f32>,
    // x night brightness, y night contrast
    night: vec4<f32>,
    // rgb sun mesh colour, w brightness
    sun_mesh: vec4<f32>,
    // x cos of the disc's angular radius, y cos of the glow quad's
    sun_size: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> sky: SkyUniform;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> clouds: CloudComposite;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var cloud_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var cloud_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var far_field: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<storage, read> cloud_ambient: array<vec4<f32>>;

const R_IN: f32 = 1.0;
const R_IN2: f32 = 1.0;
const R_OUT2: f32 = 1.050625;
const SCALE_X: f32 = 40.00004;
const SCALE_DEPTH: f32 = 160.00015;
const CAM_H: f32 = 0.0001;

fn scale(c: f32) -> f32 {
    let x = 1.0 - c;
    return 0.25 * exp(-0.00287 + x * (0.459 + x * (3.83 + x * (-6.8 + x * 5.25))));
}

fn scattering(dir: vec3<f32>) -> vec3<f32> {
    let ray = normalize(vec3(dir.x, max(dir.y, 0.0), dir.z));
    let cam = vec3(0.0, R_IN + CAM_H, 0.0);
    let far = sqrt(R_OUT2 + R_IN2 * ray.y * ray.y - R_IN2) - R_IN * ray.y;
    let start = exp(SCALE_DEPTH * -CAM_H) * scale(dot(ray, cam) / (R_IN + CAM_H));
    let seg = far * 0.5;
    let step = ray * seg;
    var p = cam + step * 0.5;
    var acc = vec3(0.0);
    let sun = sky.sun_dir.xyz;
    for (var i = 0; i < 2; i++) {
        let h = max(length(p), 1.0);
        let depth = exp(SCALE_DEPTH * (R_IN - h));
        let s = start + depth * (scale(dot(sun, p) / h) - scale(dot(ray, p) / h));
        acc += exp(-s * (sky.k_4pi.xyz + sky.k_4pi.w)) * depth * seg * SCALE_X;
        p += step;
    }
    let c = dot(sun, dir);
    let c2 = c * c;
    let base = sky.sun_sky.rgb * acc;
    let mie_phase = sky.beta_mie.x * (1.0 + c2)
        / pow(max(sky.beta_mie.y + sky.beta_mie.z * c, 1e-6), 1.5);
    var col = (0.75 + 0.75 * c2) * base * sky.k_sun.xyz + mie_phase * base * sky.k_sun.w;
    let night = sky.moon_sky.rgb * (1.0 - 0.75 * max(dir.y, 1e-4)) * sky.night.x;
    col += pow(max(night, vec3(0.0)), vec3(sky.night.y));
    col += sky.moon_halo.rgb * pow(max(dot(dir, sky.moon_dir.xyz), 0.0), sky.moon_halo.w);
    col = mix(col, sky.ground.rgb, saturate(-dir.y));
    col = mix(col, sky.fog.rgb, sky.fog.w);
    return pow(max(col * sky.params.x, vec3(0.0)), vec3(sky.params.y));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let d = normalize(in.world_position.xyz - view.world_position);
    // Bevy is right-handed: Unity's +z is Bevy's -z.
    let u = vec3(d.x, d.y, -d.z);
    let c = dot(u, sky.sun_dir.xyz);
    let disc = smoothstep(sky.sun_size.x - 1e-6, sky.sun_size.x + 1e-6, c);
    let r = acos(min(c, 1.0)) / max(acos(sky.sun_size.y), 1e-4);
    let glow = pow(saturate(1.0 - r), 2.0) * min(sky.sun_mesh.w, 1.0);
    let sun = sky.sun_mesh.rgb * (disc * sky.sun_mesh.w + glow) * saturate(25.0 * u.y);
    // Volumetric clouds composite over sun and sky (plain sum while off); uv row 0 = bottom.
    let screen = (in.position.xy - view.viewport.xy) / view.viewport.zw;
    let tod = TodLight(sky.sun_dir.xyz, sky.sun_sky.rgb, sky.k_sun.w, sky.k_4pi, sky.fog.rgb,
        sky.fog.w, sky.params.x, sky.params.y, sky.moon_halo.rgb);
    let col = clouds_over_sky(sun, scattering(u), vec2(screen.x, 1.0 - screen.y), tod, clouds,
        cloud_tex, far_field, cloud_sampler, cloud_ambient[0].rgb);
    // Custom materials don't get the camera exposure applied; PBR does it in its lighting.
    return vec4(col * sky.params.z * view.exposure, 1.0);
}
