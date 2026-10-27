//! The volumetric clouds' shader globals under their vanilla names: what VolumeClouds' C# sets
//! from the scene component, the faded weather presets' cloud configs and the sky, evaluated once
//! per frame. One map feeds our uniforms (`uniform`) and the fidelity pass dump's inputs.json,
//! where the shader oracle hands the same values to the client's kernels. `<name>#i` keys are
//! matrix columns; weather-map keys are prefixed (`weather_params`). docs/client/SKY.md
//! § Volumetric clouds says which mappings were traced in the client and which are assumed.

use super::camera::UnityCamera;
use super::{CloudSchedule, CloudSettings, weather_params};
use crate::sky::state::SkyFrame;
use bevy::math::{Mat4, Vec3};
use rsf_assets::sky::clouds::CloudConfig;
use std::collections::BTreeMap;

pub type Globals = BTreeMap<String, [f32; 4]>;

/// Cloud shadow ortho box half extent (the client's Ortho(-30000, 30000, ...)).
const SHADOW_HALF_EXTENT: f32 = 30000.0;
/// The shadow camera sits on this sphere above the ground radius, along the light.
const SHADOW_EYE_ALTITUDE: f32 = 2500.0;

fn s(x: f32) -> [f32; 4] {
    [x, 0.0, 0.0, 0.0]
}

fn put_matrix(g: &mut Globals, name: &str, m: Mat4) {
    for (i, c) in m.to_cols_array_2d().iter().enumerate() {
        g.insert(format!("{name}#{i}"), *c);
    }
}

/// Globals copied straight from a config field.
const COPIES: [(&str, &str); 28] = [
    ("_Billows", "Billows"),
    ("_BillowsGamma", "BillowsGamma"),
    ("_BillowsFrequencyCurve", "BillowsFrequencyCurve"),
    ("_Wisps", "Wisps"),
    ("_WispsGamma", "WispsGamma"),
    ("_WispsFrequencyCurve", "WispsFrequencyCurve"),
    ("_DetailTypeDensityCurve", "DetailTypeDensityCurve"),
    ("_DetailTypeHeightTransition", "DetailTypeHeightTransition"),
    ("_Coverage", "CoverageScale"),
    ("_DensityScale", "DensityScale"),
    ("_DensityCurve", "DensityCurve"),
    ("_WispsDensitySoftening", "WispsDensitySoftening"),
    ("_MSIntensity", "MSIntensity"),
    ("_MSAbsorption", "MSAbsorption"),
    ("_MSMinDepth", "MSMinDepth"),
    ("_MSDepthFalloff", "MSDepthFalloff"),
    ("_Absorption", "Absorption"),
    ("_AmbientScatteringFalloff", "AmbientScatteringFalloff"),
    ("_CloudTypeTop", "CloudTypeTop"),
    ("_CloudTypeBottom", "CloudTypeBottom"),
    ("_WindShear", "WindShear"),
    ("_HorizonBuffer", "HorizonBuffer"),
    ("_CloudHazeDensity", "HazeDensity"),
    ("_CloudHazeHeightFalloff", "HazeHeightFalloff"),
    ("_VolumeCloudsShadowDensityScale", "ShadowDensityScale"),
    ("_VolumeCloudsAtmosphereShadowDensityScale", "AtmosphereShadowDensityScale"),
    ("_VolumeCloudsAmbientSaturation", "AmbientSaturation"),
    ("_VolumeCloudsMoonSaturation", "MoonSaturation"),
];

/// port: VolumeCloudsConfig.Lerp — every scalar (and the colour-scale evaluations) linearly.
fn lerp_field(a: &CloudConfig, b: &CloudConfig, t: f32, k: &str) -> f32 {
    a.f(k) + (b.f(k) - a.f(k)) * t
}

/// The config's colour scales (Eval*ColorScale): gradient alpha at the sun zenith / 90 (sun,
/// ambient) and (zenith - 90) / 90 (moon), unless the preset overrides them (>= 0).
fn color_scales(set: &CloudSettings, sun_zenith_deg: f32) -> [f32; 3] {
    let sun_t = (sun_zenith_deg / 90.0).clamp(0.0, 1.0);
    let moon_t = ((sun_zenith_deg - 90.0) / 90.0).clamp(0.0, 1.0);
    let c = &set.config;
    let or = |over: f32, v: f32| if over >= 0.0 { over } else { v };
    [
        or(set.sun_override, c.sun_color_scale.evaluate(sun_t)[3]),
        or(set.moon_override, c.moon_color_scale.evaluate(moon_t)[3]),
        c.ambient_color_scale.evaluate(sun_t)[3],
    ]
}

fn config(g: &mut Globals, sch: &CloudSchedule, sun_zenith_deg: f32) {
    let (a, b, t) = (&sch.prev.config, &sch.target.config, sch.blend);
    let f = |k: &str| lerp_field(a, b, t, k);
    for (global, field) in COPIES {
        g.insert(global.to_string(), s(f(field)));
    }
    // Traced: bottom offset/scale take the config's End/Start. The static reading "Lerp never
    // writes BottomEnd, so 0" is wrong: the runtime trace uploads 0.55 (tools/il2cpp/tracer).
    g.insert("_VerticalProfileTopOffset".into(), s(f("VerticalProfileTopStart")));
    g.insert("_VerticalProfileTopScale".into(), s(f("VerticalProfileTopEnd")));
    g.insert("_VerticalProfileBottomOffset".into(), s(f("VerticalProfileBottomEnd")));
    g.insert("_VerticalProfileBottomScale".into(), s(f("VerticalProfileBottomStart")));
    g.insert(
        "_Eccentricity".into(),
        ["SunEccentricity1", "SunEccentricity2", "MoonEccentricity1", "MoonEccentricity2"].map(f),
    );
    g.insert(
        "_ScatterBrightnessContrast".into(),
        ["DirectScatterBrightness", "DirectScatterContrast", "AmbientScatterBrightness", "AmbientScatterContrast"]
            .map(f),
    );
    let wind = [0, 1].map(|i| a.wind_vector[i] + (b.wind_vector[i] - a.wind_vector[i]) * t);
    g.insert("_VolumeCloudsWindVector".into(), [wind[0], wind[1], 0.0, 0.0]);
    let (ca, cb) = (color_scales(&sch.prev, sun_zenith_deg), color_scales(&sch.target, sun_zenith_deg));
    let mut cs = [0, 1, 2].map(|i| ca[i] + (cb[i] - ca[i]) * t);
    // The weather.vclouds_*_color_scale convars override the lerped result.
    for (i, over) in [(0, sch.sun_convar), (1, sch.moon_convar)] {
        if over >= 0.0 {
            cs[i] = over;
        }
    }
    g.insert("_VolumeCloudsSunColorScale".into(), s(cs[0]));
    g.insert("_VolumeCloudsMoonColorScale".into(), s(cs[1]));
    g.insert("_VolumeCloudsAmbientColorScale".into(), s(cs[2]));
}

/// Where a ray from `o` along unit `l` leaves the origin-centred sphere of radius `r` (o inside).
fn sphere_exit(o: Vec3, l: Vec3, r: f32) -> Vec3 {
    let b = o.dot(l);
    let t = -b + (b * b - (o.length_squared() - r * r)).max(0.0).sqrt();
    o + l * t
}

/// The cloud shadow ortho box in the planet frame (world y + ground radius): the client's eye is
/// where a ray from (cam.x, R, cam.z) towards the light meets the R + 2500 sphere, looking back
/// along the light with near/far 0/2R (research/il2cpp/clouds.md; the light vector's sign is
/// not settled against a capture).
fn shadow(g: &mut Globals, cam: &UnityCamera, light: Vec3, radius: f32) {
    let l = light.normalize_or(Vec3::Y);
    let right = l.cross(Vec3::Z).try_normalize().unwrap_or(Vec3::X);
    let up = right.cross(l);
    let eye = sphere_exit(Vec3::new(cam.pos.x, radius, cam.pos.z), l, radius + SHADOW_EYE_ALTITUDE);
    let centre = eye - l * radius;
    let (h, d) = (SHADOW_HALF_EXTENT, radius);
    let inv = Mat4::from_cols(
        (right * h).extend(0.0),
        (up * h).extend(0.0),
        (l * (-2.0 * d)).extend(0.0),
        (centre + l * d).extend(1.0),
    );
    put_matrix(g, "_ShadowInvViewProjMatrix", inv);
    let rows = [right / h, up / h, -l / d];
    let vp = Mat4::from_cols_array_2d(&[
        [rows[0].x, rows[1].x, rows[2].x, 0.0],
        [rows[0].y, rows[1].y, rows[2].y, 0.0],
        [rows[0].z, rows[1].z, rows[2].z, 0.0],
        [-rows[0].dot(centre), -rows[1].dot(centre), -rows[2].dot(centre), 1.0],
    ]);
    put_matrix(g, "_CloudShadowViewProj", vp);
    g.insert("_CloudShadowNearFar".into(), [0.0, 2.0 * d, 0.0, 0.0]);
    // Not vanilla globals: the oracle's shadow dispatch size and `_StepCount` (rsf.* keys are
    // dropped from its globals).
    g.insert("rsfCloudShadowSize".into(), s(super::SHADOW_SIZE as f32));
    g.insert("rsfCloudShadowSteps".into(), s(super::SHADOW_STEPS as f32));
}

/// Wind scroll accumulated by the caller (zero in fidelity runs: vanilla's is unknowable).
#[derive(Clone, Copy, Default)]
pub struct Scroll {
    pub weather: [f32; 2],
    pub detail: [f32; 2],
}

/// Every cloud global for one frame. `size` = the march output (the screen in fidelity runs).
pub fn evaluate(
    sch: &CloudSchedule,
    sky: &SkyFrame,
    cam: &UnityCamera,
    size: (u32, u32),
    time: f32,
    scroll: Scroll,
) -> Globals {
    let mut g = Globals::new();
    let set = &sch.target;
    let radius = set.component("GroundRadius");
    config(&mut g, sch, sky.celestial.sun_zenith.to_degrees());
    weather_params::put(&mut g, "", &sch.target.config, Some(sch.target_seed));
    weather_params::put(&mut g, "prev:", &sch.prev.config, Some(sch.prev_seed));
    // Cirrus maps keep their config's offsets: the client stores NoiseOffsets.Random only for the
    // cloud maps, and the runtime trace's cirrus kernel inputs equal the serialized offsets.
    weather_params::put(&mut g, "cirrus:", &sch.target.cirrus, None);
    weather_params::put(&mut g, "cirrus_prev:", &sch.prev.cirrus, None);
    let mut put = |k: &str, v: [f32; 4]| {
        g.insert(k.to_string(), v);
    };
    put("_LerpT", s(sch.blend));
    put("_VolumeCloudsGroundRadius", s(radius));
    put("_VolumeCloudsWeatherMapScale", s(set.component("WeatherTextureScale") * 1e-4));
    put("_CirrusWeatherMapScale", s(set.component("CirrusWeatherTextureScale") * 1e-4));
    put("_DetailScale", s(set.component("DetailNoiseScale") * 1e-3));
    put("_MipDistance", s(set.component("MipDistance")));
    put("_VCloudsSunContrast", s(set.component("SunColorApplyContrast")));
    put("_VCloudsSunFogginess", s(set.component("SunColorApplyFogginess")));
    put("_CirrusOpaqueness", s(set.cirrus.f("Opaqueness")));
    put("_CirrusAbsorption", s(set.cirrus.f("Absorption")));
    put("_CirrusEccentricity", s(set.cirrus.f("Eccentricity")));
    put("_VolumeCloudsWeatherScrollOffset", [scroll.weather[0], scroll.weather[1], 0.0, 0.0]);
    put("_DetailScrollOffset", [scroll.detail[0], scroll.detail[1], 0.0, 0.0]);
    put("_TOD_LerpValue", s(sky.lerp));
    put("TOD_LocalLightDirection", [sky.light_dir[0], sky.light_dir[1], sky.light_dir[2], 0.0]);
    put("_StepCount", s(super::STEP_COUNT as f32));
    put("_StepCountLow", s(super::STEP_COUNT_LOW as f32));
    put("_SizeDivisor", s(1.0));
    put("_RenderType", s(0.0));
    put("_BlueNoiseOffset", [0.0; 4]);
    put("_OutputImageSize", [size.0 as f32, size.1 as f32, 0.0, 0.0]);
    put("_Time", [time / 20.0, time, time * 2.0, time * 3.0]);
    shadow(&mut g, cam, Vec3::from_array(sky.light_dir), radius);
    g
}
