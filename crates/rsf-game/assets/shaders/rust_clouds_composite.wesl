// rsf-game volumetric clouds over the sky (our own code): the cloud branch of Rust's
// `Hidden/Time of Day/Scattering` pass, written from its disassembly. The far-field atmosphere
// dims and fills the sky, then the march output (direct, ambient, haze weight, opacity), softened
// by a coverage-wide 3x3 tent, lays the clouds over it, lit by the sun colour TOD's scattering
// gives along the sun direction, the moon, and the sampled cloud ambient. Unity units in and out;
// called from rust_sky.wesl, Rust side src/sky/clouds/composite.rs.

struct CloudComposite {
    // x enabled, y _TOD_LerpValue, zw _CloudTexSize.zw (texels)
    misc: vec4<f32>,
    // _VolumeCloudsSunColorScale, _VolumeCloudsMoonColorScale, _VolumeCloudsMoonSaturation,
    // _VolumeCloudsAmbientColorScale
    scale: vec4<f32>,
    // _VolumeCloudsAmbientSaturation, _VCloudsSunContrast, _VCloudsSunFogginess
    flags: vec4<f32>,
}

// TOD's inputs the cloud lighting reads (linear colours, as rust_sky.wesl's uniform holds them).
struct TodLight {
    sun_dir: vec3<f32>,
    sun_sky: vec3<f32>,
    k_sun_w: f32,
    k_4pi: vec4<f32>,
    fog: vec3<f32>,
    fogginess: f32,
    brightness: f32,
    contrast: f32,
    moon_halo: vec3<f32>,
}

const R_IN: f32 = 1.0;
const R_OUT2: f32 = 1.050625;
const SCALE_X: f32 = 40.00004;
const SCALE_DEPTH: f32 = 160.00015;
const CAM_H: f32 = 0.0001;
const LUMA: vec3<f32> = vec3(0.2126, 0.7152, 0.0722);

fn scale_fn(c: f32) -> f32 {
    let x = 1.0 - c;
    return 0.25 * exp(-0.00287 + x * (0.459 + x * (3.83 + x * (-6.8 + x * 5.25))));
}

// TOD's two-sample in-scatter integral along `ray` (no phase), as the pass runs it for the sun.
fn inscatter(ray: vec3<f32>, sun: vec3<f32>, k_4pi: vec4<f32>) -> vec3<f32> {
    let cam = vec3(0.0, R_IN + CAM_H, 0.0);
    let far = sqrt(R_OUT2 + ray.y * ray.y - 1.0) - R_IN * ray.y;
    let start = exp(SCALE_DEPTH * -CAM_H) * scale_fn(dot(ray, cam) / (R_IN + CAM_H));
    let seg = far * 0.5;
    var p = cam + ray * seg * 0.5;
    var acc = vec3(0.0);
    for (var i = 0; i < 2; i++) {
        let h = max(length(p), 1.0);
        let depth = exp(SCALE_DEPTH * (R_IN - h));
        let s = start + depth * (scale_fn(dot(sun, p) / h) - scale_fn(dot(ray, p) / h));
        acc += exp(-s * (k_4pi.xyz + k_4pi.w)) * depth * seg * SCALE_X;
        p += ray * seg;
    }
    return acc;
}

fn cloud_sun(t: TodLight, c: CloudComposite) -> vec3<f32> {
    let dir = normalize(vec3(t.sun_dir.x, max(t.sun_dir.y, 1e-4), t.sun_dir.z));
    let up = saturate(t.sun_dir.y);
    var sun = inscatter(dir, t.sun_dir, t.k_4pi) * t.sun_sky * t.k_sun_w * (up * 215.0 + 35.0) * 0.5;
    let night = saturate((0.09 - c.misc.y) * 11.111111);
    let day = saturate((c.misc.y - 0.1) * 1.1111111);
    let lit = sun * day;
    sun = c.flags.z * ((t.fog - lit) * t.fogginess) + lit;
    let b = sun * t.brightness;
    sun = c.flags.y * (pow(b, vec3(t.contrast)) - b) + b;
    sun *= c.scale.x;
    let moon_l = dot(t.moon_halo, LUMA);
    let moon = mix(vec3(moon_l), t.moon_halo, c.scale.z) * 10.0;
    return sun + night * (moon * t.brightness * c.scale.y - sun);
}

fn cloud_ambient(t: TodLight, c: CloudComposite, ambient: vec3<f32>) -> vec3<f32> {
    let k = saturate(t.sun_dir.y) * 0.5 + 1.0;
    let a = ambient * c.scale.w * 1.5 * k;
    return mix(vec3(dot(a, LUMA)), a, c.flags.x);
}

// `uv` in Unity's render-texture convention (v = 0 at the bottom).
fn clouds_over_sky(
    lit: vec3<f32>,
    sky: vec3<f32>,
    uv: vec2<f32>,
    t: TodLight,
    c: CloudComposite,
    cloud_tex: texture_2d<f32>,
    far_field: texture_2d<f32>,
    smp: sampler,
    ambient: vec3<f32>,
) -> vec3<f32> {
    if c.misc.x < 0.5 {
        return lit + sky;
    }
    let ff = textureSampleLevel(far_field, smp, uv, 0.0);
    let base = lit + sky * ff.a + ff.rgb;
    let centre = textureSampleLevel(cloud_tex, smp, uv, 0.0);
    let o = (1.0 - centre.w) / c.misc.zw;
    var cl = centre * 0.25;
    for (var i = 0; i < 9; i++) {
        let d = vec2(f32(i % 3) - 1.0, f32(i / 3) - 1.0);
        let w = select(0.125, 0.0625, abs(d.x) + abs(d.y) > 1.5);
        if i != 4 {
            cl += textureSampleLevel(cloud_tex, smp, uv + d * o, 0.0) * w;
        }
    }
    let light = cl.x * cloud_sun(t, c) + cl.y * cloud_ambient(t, c, ambient) + ff.rgb * cl.z;
    return base * (1.0 - cl.w) + light;
}
