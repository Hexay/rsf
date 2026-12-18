//! Climate's weather getters over `rsf_io::climate`: `Climate.Update`'s `WeatherState` from the
//! TOD clock (`Cycle.Ticks`), `World.Seed`, the `weather.*` convars (chances, overrides,
//! `rain_grace_active`: `super::rain_grace`) and truth `weather.json`'s presets. Without the
//! presets or the clock only the overrides apply (unset reads 0). DeepSea portals: not modelled.

use bevy_ecs::prelude::*;
use rsf_io::climate::{self, Fields, Presets, Weather};
use rsf_physics::Vec3 as PVec3;

use super::tod::TodClock;
use crate::conn::convars::ConsoleVars;
use crate::emit::live::deep_sea::{ENTRANCE, EXIT, is_inside_portal};
use crate::populate::Spawner;

/// truth weather.json (`Climate.WeatherPresets`, `Climate.Weather`).
#[derive(Resource, Debug, Clone)]
pub struct WeatherPresets(pub Presets);

/// Inserts the presets when `<truth>/weather.json` exists.
pub fn load(world: &mut World, path: &std::path::Path) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    match serde_json::from_str(&text).map_err(|e| e.to_string()).and_then(|v| Presets::from_json(&v)) {
        Ok(p) => world.insert_resource(WeatherPresets(p)),
        Err(e) => tracing::warn!("weather: {}: {e}", path.display()),
    }
}

fn var(world: &World, name: &str) -> Option<f32> {
    world.get_resource::<ConsoleVars>()?.get(name)?.parse().ok()
}

/// `WeatherOverrides`: the override convars (unset = -1, `Reset`).
fn overrides(world: &World) -> Fields {
    let o = |n: &str| var(world, n).unwrap_or(-1.0);
    Fields {
        wind: o("weather.wind"),
        rain: o("weather.rain"),
        thunder: o("weather.thunder"),
        rainbow: o("weather.rainbow"),
        fogginess: o("weather.fog"),
        coverage: o("weather.cloud_coverage"),
        ocean: o("weather.ocean_scale"),
    }
}

/// `Climate.Weather` as the chance convars set it (`Mathf.Clamp01`), else the prefab's.
fn chances(world: &World, p: &Presets) -> [f32; 6] {
    const NAMES: [&str; 6] = ["clear", "dust", "fog", "overcast", "storm", "rain"];
    std::array::from_fn(|i| var(world, &format!("weather.{}_chance", NAMES[i])).map_or(p.chances[i], |v| v.clamp(0.0, 1.0)))
}

/// `Climate.Update` at this frame's clock; `None` without the presets or the TOD clock.
pub fn state(world: &World) -> Option<Weather> {
    let p = &world.get_resource::<WeatherPresets>()?.0;
    let ticks = world.get_resource::<TodClock>()?.cycle.ticks();
    let seed = world.get_resource::<crate::world::WorldInfo>().map_or(0, |w| w.seed);
    Some(climate::update(p, ticks, seed, &chances(world, p), super::rain_grace::active(world), overrides(world)))
}

/// `Climate.WeatherState.OceanScale` (the mainland Beaufort `WaterSystem.UpdateOceanSimulation` reads).
pub fn ocean_scale(world: &World) -> Option<f32> {
    state(world).map(|w| w.state.ocean)
}

/// Overrides only (no presets or clock): the override, 0 when unset.
fn fallback(v: f32) -> f32 {
    v.max(0.0)
}

/// `TerrainMeta.BiomeMap.GetBiome(pos, mask)` (0 without a map).
fn biome(world: &World, at: PVec3, mask: i32) -> f32 {
    world.get_resource::<Spawner>().map_or(0.0, |sp| {
        let l = sp.layers();
        l.biome.biome(l.normalize(at.x), l.normalize(at.z), mask)
    })
}

/// port: Climate.GetFog
#[crate::probe::hit]
pub fn fog(world: &World, _at: PVec3) -> f32 {
    state(world).map_or_else(|| fallback(overrides(world).fogginess), |w| climate::fog(&w))
}

/// port: Climate.GetRain — all of it inside a deep sea portal, else less over arid ground and
/// none over arctic.
#[crate::probe::hit]
pub fn rain(world: &World, at: PVec3) -> f32 {
    let w = state(world).unwrap_or_else(|| overrides_only(world));
    if !w.initialized() {
        return 0.0;
    }
    if is_inside_portal(world, at, ENTRANCE) || is_inside_portal(world, at, EXIT) {
        return w.state.rain;
    }
    if w.state.rain == 0.0 {
        return 0.0;
    }
    climate::rain(&w, biome(world, at, 1), biome(world, at, 8))
}

/// port: Climate.GetSnow — the rain over arctic ground, none in the deep sea's entrance portal.
#[crate::probe::hit]
pub fn snow(world: &World, at: PVec3) -> f32 {
    let w = state(world).unwrap_or_else(|| overrides_only(world));
    if !w.initialized() {
        return 0.0;
    }
    let arctic = biome(world, at, 8);
    if arctic != 0.0 && is_inside_portal(world, at, ENTRANCE) {
        return 0.0;
    }
    climate::snow(&w, arctic)
}

/// A `Weather` holding only the overrides, counted as initialized.
fn overrides_only(world: &World) -> Weather {
    let o = overrides(world);
    let state = Fields { rain: fallback(o.rain), fogginess: fallback(o.fogginess), ..Fields::default() };
    Weather { picks: [Some(0); 3], state, ..Weather::default() }
}
