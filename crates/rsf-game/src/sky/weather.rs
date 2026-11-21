//! The weather the client shows: Climate.Update's seeded preset schedule (one preset per 18 game
//! hours, the first 6 fading in with SmoothStep), with the server's replicated `weather.*`
//! convars as overrides (negative = no override), applied over TOD_Sky (WeatherPreset.Apply).

use super::state::WeatherValues;
use rsf_assets::sky::tod::{Atmosphere, Clouds, TodSky};
use rsf_assets::sky::weather::WeatherPreset;
use std::collections::HashMap;

const TICKS_PER_WEATHER: i64 = 648_000_000_000;
const TICKS_FADE: i64 = 216_000_000_000;
/// Clear, dust, fog, overcast, storm, rain chance convars; vanilla server defaults.
const CHANCES: [(&str, f32); 6] = [
    ("weather.clear_chance", 1.0),
    ("weather.dust_chance", 0.0),
    ("weather.fog_chance", 0.0),
    ("weather.overcast_chance", 0.0),
    ("weather.storm_chance", 0.0),
    ("weather.rain_chance", 0.0),
];
/// WeatherPresetType per CHANCES slot.
const KIND: [i64; 6] = [0, 3, 4, 1, 2, 5];

fn wanghash(mut x: u32) -> u32 {
    x = x ^ 61 ^ (x >> 16);
    x = x.wrapping_mul(9);
    x ^= x >> 4;
    x = x.wrapping_mul(668_265_261);
    x ^ (x >> 15)
}

fn xorshift(x: &mut u32) -> u32 {
    *x ^= *x << 13;
    *x ^= *x >> 17;
    *x ^= *x << 5;
    *x
}

fn seed_from(val: i64) -> u32 {
    let m = i64::from(u32::MAX);
    wanghash(wanghash(wanghash(((val % m + m) % m) as u32)))
}

fn convar(vars: &HashMap<String, String>, key: &str) -> Option<f32> {
    vars.get(key).and_then(|v| v.trim().parse().ok())
}

/// port: Climate.GetWeatherPreset(uint) (chance roll, then a random preset of that type)
/// port: Climate.GetWeatherPreset(uint,WeatherPresetType)
fn pick<'p>(
    presets: &'p [WeatherPreset],
    mut seed: u32,
    chances: &[f32; 6],
) -> Option<&'p WeatherPreset> {
    let total: f32 = chances.iter().sum();
    let roll = xorshift(&mut seed) as f32 * 2.328_306_4e-10 * total;
    // Climate tests rain, storm, overcast, fog, dust, then falls back to clear.
    let order = [5usize, 4, 3, 2, 1];
    let mut acc = 0.0;
    let slot = order
        .iter()
        .find(|&&s| {
            acc += chances[s];
            roll < acc
        })
        .copied()
        .unwrap_or(0);
    let of_kind: Vec<&WeatherPreset> = presets.iter().filter(|p| p.kind == KIND[slot]).collect();
    if of_kind.is_empty() {
        return None;
    }
    Some(of_kind[(xorshift(&mut seed) % of_kind.len() as u32) as usize])
}

fn smooth(a: f32, b: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let t = -2.0 * t * t * t + 3.0 * t * t;
    b * t + a * (1.0 - t)
}

fn fade_atm(a: &Atmosphere, b: &Atmosphere, t: f32) -> Atmosphere {
    Atmosphere {
        rayleigh: smooth(a.rayleigh, b.rayleigh, t),
        mie: smooth(a.mie, b.mie, t),
        brightness: smooth(a.brightness, b.brightness, t),
        contrast: smooth(a.contrast, b.contrast, t),
        directionality: smooth(a.directionality, b.directionality, t),
        fogginess: smooth(a.fogginess, b.fogginess, t),
        night_brightness: smooth(a.night_brightness, b.night_brightness, t),
        night_contrast: smooth(a.night_contrast, b.night_contrast, t),
    }
}

fn fade_clouds(a: &Clouds, b: &Clouds, t: f32) -> Clouds {
    Clouds {
        size: smooth(a.size, b.size, t),
        opacity: smooth(a.opacity, b.opacity, t),
        coverage: smooth(a.coverage, b.coverage, t),
        sharpness: smooth(a.sharpness, b.sharpness, t),
        coloring: smooth(a.coloring, b.coloring, t),
        attenuation: smooth(a.attenuation, b.attenuation, t),
        saturation: smooth(a.saturation, b.saturation, t),
        scattering: smooth(a.scattering, b.scattering, t),
        brightness: smooth(a.brightness, b.brightness, t),
    }
}

fn set(field: &mut f32, vars: &HashMap<String, String>, key: &str) {
    if let Some(v) = convar(vars, key).filter(|v| *v >= 0.0) {
        *field = v;
    }
}

/// One end of Climate's weather fade: the preset and its seed (WeatherSeedPrevious/Target).
#[cfg_attr(not(feature = "clouds"), expect(dead_code, reason = "used by sky::clouds"))]
pub struct Scheduled<'p> {
    pub preset: &'p WeatherPreset,
    pub seed: u32,
}

/// The previous and target presets of Climate.Update's schedule at `ticks`, with the fade
/// between them (WeatherStateBlend); the volumetric clouds pick configs and noise offsets by them.
#[cfg_attr(not(feature = "clouds"), expect(dead_code, reason = "used by sky::clouds"))]
pub fn schedule<'p>(
    presets: &'p [WeatherPreset],
    ticks: i64,
    seed: u32,
    vars: &HashMap<String, String>,
) -> Option<(Scheduled<'p>, Scheduled<'p>, f32)> {
    let chances = CHANCES.map(|(k, d)| convar(vars, k).unwrap_or(d));
    let slot = ticks / TICKS_PER_WEATHER + i64::from(seed);
    let blend = ((ticks % TICKS_PER_WEATHER) as f32 / TICKS_FADE as f32).clamp(0.0, 1.0);
    let end = |s: i64| {
        let seed = seed_from(s);
        pick(presets, seed, &chances).map(|preset| Scheduled { preset, seed })
    };
    Some((end(slot)?, end(slot + 1)?, blend))
}

/// port: Climate.Update. `ticks` = the sky clock,
/// `seed` = World.Seed, `fog_floor` = `climate::fog_floor`.
/// port: WeatherPreset.Override(WeatherPreset)
/// port: WeatherPreset.Max(WeatherPreset) (ClampsMin)
/// port: WeatherPreset.Apply
pub fn current(
    sky: &TodSky,
    presets: &[WeatherPreset],
    ticks: i64,
    seed: u32,
    vars: &HashMap<String, String>,
    fog_floor: f32,
) -> WeatherValues {
    let chances = CHANCES.map(|(k, d)| convar(vars, k).unwrap_or(d));
    let slot = ticks / TICKS_PER_WEATHER + i64::from(seed);
    let blend = ((ticks % TICKS_PER_WEATHER) as f32 / TICKS_FADE as f32).clamp(0.0, 1.0);
    let mut w = WeatherValues::from_sky(sky);
    if let (Some(a), Some(b)) = (
        pick(presets, seed_from(slot), &chances),
        pick(presets, seed_from(slot + 1), &chances),
    ) {
        w.atmosphere = fade_atm(&a.atmosphere, &b.atmosphere, blend);
        w.clouds = fade_clouds(&a.clouds, &b.clouds, blend);
        w.directional_light = smooth(
            a.directional_light_multiplier,
            b.directional_light_multiplier,
            blend,
        );
        w.ambient_light = smooth(
            a.ambient_light_multiplier,
            b.ambient_light_multiplier,
            blend,
        );
        w.reflection = smooth(
            a.reflection_multiplier,
            b.reflection_multiplier,
            blend,
        );
        w.sun_mesh_brightness = smooth(
            a.sun_mesh_brightness_multiplier,
            b.sun_mesh_brightness_multiplier,
            blend,
        );
    }
    let a = &mut w.atmosphere;
    set(&mut a.fogginess, vars, "weather.fog");
    a.fogginess = a.fogginess.max(fog_floor);
    set(&mut a.rayleigh, vars, "weather.atmosphere_rayleigh");
    set(&mut a.mie, vars, "weather.atmosphere_mie");
    set(&mut a.brightness, vars, "weather.atmosphere_brightness");
    set(&mut a.contrast, vars, "weather.atmosphere_contrast");
    set(
        &mut a.directionality,
        vars,
        "weather.atmosphere_directionality",
    );
    let c = &mut w.clouds;
    set(&mut c.size, vars, "weather.cloud_size");
    set(&mut c.opacity, vars, "weather.cloud_opacity");
    set(&mut c.coverage, vars, "weather.cloud_coverage");
    set(&mut c.sharpness, vars, "weather.cloud_sharpness");
    set(&mut c.coloring, vars, "weather.cloud_coloring");
    set(&mut c.attenuation, vars, "weather.cloud_attenuation");
    set(&mut c.saturation, vars, "weather.cloud_saturation");
    set(&mut c.scattering, vars, "weather.cloud_scattering");
    set(&mut c.brightness, vars, "weather.cloud_brightness");
    set(
        &mut w.directional_light,
        vars,
        "weather.directional_light_multiplier",
    );
    set(
        &mut w.ambient_light,
        vars,
        "weather.ambient_light_multiplier",
    );
    set(&mut w.reflection, vars, "weather.reflection_multiplier");
    set(
        &mut w.sun_mesh_brightness,
        vars,
        "weather.sun_mesh_brightness_multiplier",
    );
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_match_unity_seedrandom() {
        // Wanghash(1) and Xorshift(1) worked by hand from SeedRandom.cs.
        assert_eq!(wanghash(1), 663_891_101);
        let mut x = 1u32;
        assert_eq!(xorshift(&mut x), 270_369);
        assert_eq!(smooth(0.0, 1.0, 0.5), 0.5);
    }
}
