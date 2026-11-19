//! `Climate.GetTemperature`: the biome's `ClimateParameters.Temperature` curve at the TOD hour,
//! blended toward the second-strongest biome by its weight. Curves (wrap mode Loop, oracle
//! `curve-climate`; the bake drops it): placebake `--climate`
//! (`config::DEFAULT_CLIMATE`); hour: `TOD_Sky.Cycle.Hour` (`super::tod`, from the restored
//! EnvSync's `environment.dateTime` and the baked TOD_Time). Weather does not enter it.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use serde_json::Value;

use super::tod::{TimeCurves, TodClock};
use crate::entity::saved::Restored;
use std::sync::Mutex;

use crate::math::curve::{Cache, evaluate_loop_cached};
use crate::populate::Spawner;

/// `Climate.climateLookup` order, `TerrainBiome.TypeToIndex`.
const BIOMES: [&str; 5] = ["Arid", "Temperate", "Tundra", "Arctic", "Jungle"];

#[derive(Resource, Debug)]
pub struct Climate {
    curves: [Vec<[f32; 4]>; 5],
    /// Each curve object's segment cache (`rsf_farm::curve` § Gotcha). Not saved by vanilla: a
    /// restored world starts empty.
    caches: Mutex<[Cache; 5]>,
    /// The map scene's `TOD_Time.DayLengthInMinutes` (`env.daylength` overrides it).
    day_length_minutes: f32,
    /// `TOD_Time.TimeCurve` sampled at linear hours 0..=24 (identity without `UseTimeCurve`).
    time_curve: [f32; 25],
}

fn keys(v: &Value) -> Vec<[f32; 4]> {
    let f = |k: &Value, i: usize| k.get(i).and_then(Value::as_f64).map_or(f32::NAN, |x| x as f32);
    v.as_array().into_iter().flatten().map(|k| [f(k, 0), f(k, 1), f(k, 2), f(k, 3)]).collect()
}

impl Climate {
    /// Without `tod_time` (an older bake): a linear 45 min day.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let tod = &v["tod_time"];
        let mut time_curve: [f32; 25] = std::array::from_fn(|h| h as f32);
        if let Some(s) = tod["time_curve"].as_array().filter(|s| s.len() == 25) {
            for (o, x) in time_curve.iter_mut().zip(s) {
                *o = x.as_f64().ok_or("tod_time.time_curve: not a number")? as f32;
            }
        }
        Ok(Self {
            curves: BIOMES.map(|b| keys(&v[b]["temperature"])),
            caches: Mutex::default(),
            day_length_minutes: tod["day_length_minutes"].as_f64().map_or(45.0, |d| d as f32),
            time_curve,
        })
    }
}

/// Inserts the curves when the file exists (else temperature stays 15 °C).
pub fn load(world: &mut World, path: &std::path::Path) {
    let Ok(text) = std::fs::read_to_string(path) else {
        tracing::warn!("climate: {} missing (placebake --climate) — 15 °C everywhere", path.display());
        return;
    };
    match Climate::from_json(&text) {
        Ok(c) => {
            let mut q = world.query::<&Restored>();
            let env = q.iter(world).find_map(|r| r.0.environment.as_ref().map(|e| (e.date_time, e.rain_grace_start_ticks)));
            if let Some((dt, grace)) = env {
                world.insert_resource(TodClock::load(dt, TimeCurves::new(&c.time_curve), c.day_length_minutes));
                super::rain_grace::restore(world, grace);
            }
            let truth = world.get_resource::<crate::config::ServerConfig>().map(|c| c.truth.join("weather.json"));
            truth.inspect(|p| super::weather::load(world, p));
            world.insert_resource(c);
            tracing::info!("climate {}: TOD hour at startup {:?}", path.display(), super::tod::hour(world));
        }
        Err(e) => tracing::warn!("climate: {}: {e}", path.display()),
    }
}

fn index(biome_type: i32) -> usize {
    (biome_type.max(1).trailing_zeros() as usize).min(BIOMES.len() - 1)
}

/// port: Climate.GetTemperature — `None` without the curves, the TOD clock or the biome map
/// (vanilla's 15 °C then); not DeepSea.
#[crate::probe::hit]
pub fn temperature(world: &World, at: PVec3) -> Option<f32> {
    temperature_at(world, at, super::tod::hour(world)?)
}

/// [`temperature`] at `hour`.
pub fn temperature_at(world: &World, at: PVec3, hour: f32) -> Option<f32> {
    let c = world.get_resource::<Climate>()?;
    let layers = world.get_resource::<Spawner>()?.layers();
    let (x, z) = (layers.normalize(at.x), layers.normalize(at.z));
    let first = layers.biome.max_type(x, z, !0);
    let second = layers.biome.max_type(x, z, !first);
    let t = layers.biome.biome(x, z, second);
    let a = c.evaluate(index(first), hour);
    let b = c.evaluate(index(second), hour);
    Some(crate::math::mathf::lerp_exact(a, b, t))
}

impl Climate {
    /// `climateLookup[i].Temperature.Evaluate(hour)` through that curve's cache.
    fn evaluate(&self, i: usize, hour: f32) -> f32 {
        let mut caches = self.caches.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        evaluate_loop_cached(&self.curves[i], hour, &mut caches[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::curve::evaluate_loop;

    #[test]
    fn curves_by_biome_index() {
        let json = r#"{"Temperate": {"temperature": [[0.0, 8.0, 0.0, 0.0], [14.0, 22.0, 0.0, 0.0]]},
                       "Arctic": {"temperature": [[0.0, -35.0, 0.0, 0.0]]}}"#;
        let c = Climate::from_json(json).unwrap();
        assert_eq!(index(2), 1, "Temperate");
        assert_eq!(index(8), 3, "Arctic");
        assert_eq!(evaluate_loop(&c.curves[index(2)], 14.0), 8.0, "the last key wraps to the first");
        // Not exactly 15: the native cache rounds 1/dx before squaring it.
        assert!((evaluate_loop(&c.curves[index(2)], 7.0) - 15.0).abs() < 1e-5, "flat tangents: the midpoint");
        assert_eq!(evaluate_loop(&c.curves[index(8)], 12.0), -35.0);
        assert!(c.curves[index(1)].is_empty(), "absent biome");
    }
}
