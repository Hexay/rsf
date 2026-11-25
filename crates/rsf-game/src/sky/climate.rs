//! Climate.Update's fogginess floor (ClampsMin): the camera's dominant biome's FogDensity at the
//! time of day; TOD fogginess = max(weather fog, floor). docs/archive/il2cpp/sky-environment.md.

use super::celestial::Celestial;
use super::state::inverse_lerp;
use rsf_assets::sky::weather::{BiomeClimate, Climate, Four};

/// port: Climate.Value4.FindBlendParameters, then Lerp(src, dst, t)
fn at_time_of_day(v: &Four<f32>, c: &Celestial, hour: f32) -> f32 {
    let (to_rise, to_set) = ((c.sunrise - hour).abs(), (c.sunset - hour).abs());
    let t = (180.0 - c.sun_zenith.to_degrees()) / 180.0;
    let k = 1.0 / 9.0;
    let (src, dst, f) = if to_rise < to_set {
        if t < 0.5 {
            (v.night, v.dawn, inverse_lerp(0.5 - k, 0.5, t))
        } else {
            (v.dawn, v.noon, inverse_lerp(0.5, 0.5 + k, t))
        }
    } else if t > 0.5 {
        (v.noon, v.dusk, inverse_lerp(0.5 + k, 0.5, t))
    } else {
        (v.dusk, v.night, inverse_lerp(0.5, 0.5 - k, t))
    };
    src + (dst - src) * f
}

/// `TerrainBiome` bit (`biome_switch::biome_max_type`) to its ClimateParameters.
fn parameters(c: &Climate, biome: u32) -> &BiomeClimate {
    match biome {
        1 => &c.arid,
        4 => &c.tundra,
        8 => &c.arctic,
        16 => &c.jungle,
        _ => &c.temperate,
    }
}

/// Climate's easing of ClampsMin.Fogginess toward the floor, per second: Lerp(cur, floor,
/// 0.5 dt) each frame. The 2026-10-27 runtime trace fits exp(-0.495 t) rising and falling.
const EASE_PER_SECOND: f32 = 0.5;

// TODO: DeepSea's parameters at sea; this uses the map biome everywhere.
/// The settled floor for the dominant map biome (the trace's noon values match it unblended).
pub fn fog_floor(c: &Climate, biome: u32, cel: &Celestial, hour: f32) -> f32 {
    at_time_of_day(&parameters(c, biome).fog_density, cel, hour)
}

/// One frame of the client's easing; `snap` on load (the client blends at 1 while loading).
pub fn ease_floor(cur: Option<f32>, floor: f32, dt: f32, snap: bool) -> f32 {
    match cur {
        Some(c) if !snap => c + (floor - c) * (EASE_PER_SECOND * dt).min(1.0),
        _ => floor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cel(zenith_deg: f32) -> Celestial {
        Celestial {
            sun_zenith: zenith_deg.to_radians(),
            sun_azimuth: 0.0,
            moon_zenith: 0.0,
            moon_azimuth: 0.0,
            sunrise: 6.0,
            sunset: 18.0,
            sidereal: 0.0,
        }
    }

    #[test]
    fn blends_by_sun_zenith_on_the_nearer_side() {
        let v = Four { dawn: 0.55, noon: 0.25, dusk: 0.55, night: 0.4 };
        assert_eq!(at_time_of_day(&v, &cel(30.0), 12.0), 0.25, "noon past the 20 degree band");
        assert_eq!(at_time_of_day(&v, &cel(90.0), 6.0), 0.55, "sunrise = dawn");
        assert_eq!(at_time_of_day(&v, &cel(90.0), 18.0), 0.55, "sunset = dusk");
        assert_eq!(at_time_of_day(&v, &cel(150.0), 23.0), 0.4, "night");
        let mid = at_time_of_day(&v, &cel(80.0), 7.0);
        assert!((mid - 0.4).abs() < 1e-5, "halfway dawn to noon: {mid}");
    }

    #[test]
    fn easing_halves_in_the_traced_time() {
        assert_eq!(ease_floor(None, 0.25, 0.02, false), 0.25, "first frame snaps");
        assert_eq!(ease_floor(Some(0.25), 0.05, 0.02, true), 0.05, "scene change snaps");
        // 50 fps for 1.39 s: the trace's half-life of the gap to the floor.
        let mut f = 0.25;
        for _ in 0..69 {
            f = ease_floor(Some(f), 0.05, 0.02, false);
        }
        assert!((f - 0.15).abs() < 0.005, "half the 0.2 gap closed: {f}");
    }
}
