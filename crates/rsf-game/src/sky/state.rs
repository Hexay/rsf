//! One evaluation of the sky for a clock and weather: TOD_Sky.UpdateCelestials' colour and light
//! half plus the scattering inputs. Bevy-free; `lighting` and the sky material consume it.

use super::celestial::{self, Celestial, orbital_to_local};
use super::scatter::{self, Inputs};
use rsf_assets::sky::gradient::Gradient;
use rsf_assets::sky::tod::{Atmosphere, Clouds, TodSky};

type V3 = [f32; 3];

/// Weather-driven values that replace or scale TOD_Sky's own (WeatherPreset.Apply + multipliers).
#[derive(Debug, Clone, PartialEq)]
pub struct WeatherValues {
    pub atmosphere: Atmosphere,
    pub clouds: Clouds,
    pub directional_light: f32,
    pub ambient_light: f32,
    pub reflection: f32,
    pub sun_mesh_brightness: f32,
}

impl WeatherValues {
    /// TOD_Sky's serialized settings with no weather on top.
    pub fn from_sky(sky: &TodSky) -> Self {
        Self {
            atmosphere: sky.atmosphere.clone(),
            clouds: sky.clouds.clone(),
            directional_light: 1.0,
            ambient_light: 1.0,
            reflection: 1.0,
            sun_mesh_brightness: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkyFrame {
    pub celestial: Celestial,
    /// 0 at night .. 1 by day (sun zenith 105 -> 90 degrees).
    pub lerp: f32,
    pub sun_dir: V3,
    pub moon_dir: V3,
    /// Where the light comes from: the sun or moon, never lower than Light.MinimumHeight.
    pub light_dir: V3,
    /// The Light component's colour (gamma, alpha applied) and intensity (runtimeLightIntensity x
    /// visibility); `lighting::sun_linear` turns them into the radiance RRP shades with.
    pub light_color: V3,
    pub light_intensity: f32,
    pub shadow_strength: f32,
    /// TOD AmbientColor (gamma) and the ambient multiplier it is used with.
    pub ambient_color: V3,
    pub ambient_intensity: f32,
    /// RenderSettings.reflectionIntensity: 0 at night, so probe reflections fade through
    /// twilight; shaders get GammaToLinearSpace of it (`global_SkyReflection_HDR.x`).
    pub reflection_intensity: f32,
    /// TOD colours as stored (gamma). TOD's shaders get them unconverted, like every global the
    /// client sets: SetGlobalColor is SetGlobalVector in the client binary, and captures show
    /// `TOD_SunSkyColor` (0.75, 0.839, 1) at noon (docs/client/SKY.md).
    pub fog_color: V3,
    pub sun_mesh_color: V3,
    pub sun_mesh_brightness: f32,
    pub cloud_color: V3,
    pub scatter: Inputs,
    pub clouds: Clouds,
}

fn apply_alpha(g: &Gradient, t: f32) -> V3 {
    let [r, gr, b, a] = g.evaluate(t);
    [r * a, gr * a, b * a]
}

fn lerp3(a: V3, b: V3, t: f32) -> V3 {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Unity's `Color.linear` (sRGB decode).
pub fn to_linear(c: V3) -> V3 {
    c.map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
}

pub(super) fn inverse_lerp(a: f32, b: f32, v: f32) -> f32 {
    ((v - a) / (b - a)).clamp(0.0, 1.0)
}

/// port: TOD_Sky.UpdateCelestials (colours, light) + UpdateShaderProperties' scattering inputs
pub fn evaluate(sky: &TodSky, date: (i32, u32, u32, f32), w: &WeatherValues) -> SkyFrame {
    let c = celestial::compute(
        sky.latitude,
        sky.longitude,
        sky.utc,
        date,
        sky.moon.position == 1,
    );
    let (sun_z, moon_z) = (c.sun_zenith.to_degrees(), c.moon_zenith.to_degrees());
    let lerp = inverse_lerp(105.0, 90.0, sun_z);
    let day_t = (sun_z / 90.0).clamp(0.0, 1.0);
    let night_t = ((sun_z - 90.0) / 90.0).clamp(0.0, 1.0);
    let fog = w.atmosphere.fogginess;
    let moon_up = ((90.0 - moon_z) / 5.0).clamp(0.0, 1.0);
    let sun_vis = (1.0 - fog) * ((lerp - 0.1) / 0.9).clamp(0.0, 1.0);
    let moon_vis = (1.0 - fog) * ((0.1 - lerp) / 0.1).clamp(0.0, 1.0) * moon_up;
    let (d, n) = (&sky.day, &sky.night);
    let moon_sky = apply_alpha(&n.sky, night_t);
    let is_day = lerp > 0.1;
    let (phase, vis, color, zenith, azimuth) = if is_day {
        (
            d,
            sun_vis,
            apply_alpha(&d.light, day_t),
            c.sun_zenith,
            c.sun_azimuth,
        )
    } else {
        (
            n,
            moon_vis,
            apply_alpha(&n.light, night_t),
            c.moon_zenith,
            c.moon_azimuth,
        )
    };
    // runtimeLightIntensity = LightIntensity x DirectionalLightMultiplier (x ocean factor, 1 on
    // land); runtimeAmbientMultiplier likewise x AmbientLightMultiplier (x environment and ocean
    // factors, 1 outdoors). Client RustCamera code, docs/client/SKY.md.
    let intensity = phase.light_intensity * w.directional_light * vis;
    let max_zenith = (1.0 - sky.light_min_height) * std::f32::consts::FRAC_PI_2;
    let ambient_mult = (n.ambient_multiplier
        + (d.ambient_multiplier - n.ambient_multiplier) * lerp)
        * w.ambient_light;
    let reflection = (n.reflection_multiplier
        + (d.reflection_multiplier - n.reflection_multiplier) * lerp)
        * w.reflection;
    let halo_size = sky.moon.halo_size.max(1e-3);
    let ambient_color = lerp3(
        apply_alpha(&n.ambient, night_t),
        apply_alpha(&d.ambient, day_t),
        lerp,
    );
    let sun_dir = orbital_to_local(c.sun_zenith, c.sun_azimuth);
    let moon_dir = orbital_to_local(c.moon_zenith, c.moon_azimuth);
    let fog_color = lerp3(
        apply_alpha(&n.fog, night_t),
        apply_alpha(&d.fog, day_t),
        lerp,
    );
    SkyFrame {
        celestial: c,
        lerp,
        sun_dir,
        moon_dir,
        light_dir: orbital_to_local(zenith.min(max_zenith), azimuth),
        light_color: color,
        light_intensity: intensity,
        shadow_strength: phase.shadow_strength,
        ambient_color,
        ambient_intensity: ambient_mult,
        reflection_intensity: reflection,
        fog_color,
        sun_mesh_color: apply_alpha(&d.body, day_t),
        sun_mesh_brightness: sky.sun.mesh_brightness * w.sun_mesh_brightness * (1.0 - fog),
        cloud_color: apply_alpha(&d.cloud, day_t),
        scatter: Inputs {
            k: scatter::constants(&w.atmosphere),
            sun: sun_dir,
            moon: moon_dir,
            sun_sky: apply_alpha(&d.sky, day_t),
            moon_sky,
            moon_halo: moon_sky.map(|v| v * sky.moon.halo_brightness * moon_up),
            moon_halo_power: 1.0 / halo_size,
            ground: ambient_color,
            fog: fog_color,
            fogginess: fog,
            brightness: w.atmosphere.brightness,
            contrast: w.atmosphere.contrast,
            night_brightness: w.atmosphere.night_brightness,
            night_contrast: w.atmosphere.night_contrast,
        },
        clouds: w.clouds.clone(),
    }
}
