//! The volumetric clouds' shader globals under their vanilla names: what VolumeClouds' C# sets
//! from the scene component, the faded weather presets' cloud configs and the sky, evaluated once
//! per frame. One map feeds our uniforms (`uniform`) and the fidelity pass dump's inputs.json,
//! where the shader oracle hands the same values to the client's kernels. `<name>#i` keys are
//! matrix columns; weather-map keys are prefixed (`weather_params`). docs/client/SKY.md
//! § Volumetric clouds says which mappings were traced in the client and which are assumed.

use super::camera::UnityCamera;
use super::scroll::Scroll;
use super::temporal::TemporalFrame;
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

/// The nearer intersection (smaller root, may be behind `o`) of the ray `o + t l` with the
/// origin-centred sphere of radius `r`.
fn sphere_near_root(o: Vec3, l: Vec3, r: f32) -> Vec3 {
    let b = o.dot(l);
    let t = -b - (b * b - (o.length_squared() - r * r)).max(0.0).sqrt();
    o + l * t
}

/// The cloud shadow ortho box in the planet frame (world y + ground radius), fitted to the
/// captured `_CloudShadowViewProj` / `_ShadowInvViewProjMatrix` (26140533): the near plane is
/// the smaller root of (cam.x, R, cam.z) + t·light on the R + 2500 sphere (the far side, behind
/// the planet), the box runs 2R towards the light, reversed-Z (ndc z 1 = near), basis
/// LookRotation(-light) with y flipped (GetGPUProjectionMatrix).
fn shadow(g: &mut Globals, cam_pos: Vec3, light: Vec3, radius: f32) {
    let l = light.normalize_or(Vec3::Y);
    let right = Vec3::Y.cross(-l).try_normalize().unwrap_or(Vec3::X);
    let up = (-l).cross(right);
    let near = sphere_near_root(Vec3::new(cam_pos.x, radius, cam_pos.z), l, radius + SHADOW_EYE_ALTITUDE);
    let (h, depth) = (SHADOW_HALF_EXTENT, 2.0 * radius);
    let inv = Mat4::from_cols(
        (right * h).extend(0.0),
        (-up * h).extend(0.0),
        (l * -depth).extend(0.0),
        (near + l * depth).extend(1.0),
    );
    put_matrix(g, "_ShadowInvViewProjMatrix", inv);
    put_matrix(g, "_CloudShadowViewProj", inv.inverse());
    g.insert("_CloudShadowNearFar".into(), [0.0, depth, 0.0, 0.0]);
    // Not vanilla globals: the oracle's shadow dispatch size and `_StepCount` (rsf.* keys are
    // dropped from its globals).
    g.insert("rsfCloudShadowSize".into(), s(super::SHADOW_SIZE as f32));
    g.insert("rsfCloudShadowSteps".into(), s(super::SHADOW_STEPS as f32));
}

/// Every cloud global for one frame. `size` = the full cloud image (`temporal::full_size`).
pub fn evaluate(
    sch: &CloudSchedule,
    sky: &SkyFrame,
    cam: &UnityCamera,
    (size, temporal): ((u32, u32), &TemporalFrame),
    time: f32,
    scroll: Scroll,
) -> Globals {
    let mut g = Globals::new();
    let set = &sch.target;
    let radius = set.component("GroundRadius");
    config(&mut g, sch, sky.celestial.sun_zenith.to_degrees());
    weather_params::put(&mut g, "", &sch.target.config, true);
    weather_params::put(&mut g, "prev:", &sch.prev.config, true);
    weather_params::put(&mut g, "cirrus:", &sch.target.cirrus, false);
    weather_params::put(&mut g, "cirrus_prev:", &sch.prev.cirrus, false);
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
    put("_SizeDivisor", s(super::temporal::BLOCKS as f32));
    put("_CurrBlockOffsetX", s(temporal.block.x as f32));
    put("_CurrBlockOffsetY", s(temporal.block.y as f32));
    put("_FirstFrame", s(if temporal.first { 1.0 } else { 0.0 }));
    put("_RenderType", s(0.0));
    put("_BlueNoiseOffset", [temporal.blue_noise.x, temporal.blue_noise.y, 0.0, 0.0]);
    put("_OutputImageSize", [size.0 as f32, size.1 as f32, 0.0, 0.0]);
    put("_Time", [time / 20.0, time, time * 2.0, time * 3.0]);
    shadow(&mut g, cam.pos, Vec3::from_array(sky.light_dir), radius);
    put_matrix(&mut g, "_ReprojectionMatrix", temporal.reprojection);
    put_matrix(&mut g, "_CamInvViewMatrix", cam.view.inverse());
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_matrices_match_vanilla_capture() {
        // beach_inland, 26140533: TOD_LocalLightDirection, _WorldSpaceCameraPos, GroundRadius.
        let mut g = Globals::new();
        shadow(&mut g, Vec3::new(-148.79895, 1.581835, 156.124069), Vec3::new(0.369808, 0.770725, 0.518869), 60000.0);
        let want = [
            [-24430.082, 0.0, 17411.814, 0.0],
            [13419.721, -19115.035, 18828.879, 0.0],
            [-44376.988, -92487.016, -62264.258, 0.0],
            [8823.734, 78699.836, 12745.266, 1.0],
        ];
        for (i, w) in want.iter().enumerate() {
            let got = g[&format!("_ShadowInvViewProjMatrix#{i}")];
            for k in 0..4 {
                assert!((got[k] - w[k]).abs() < 5.0, "col {i}: {got:?} vs {w:?}");
            }
        }
    }
}
