//! `Climate.GetTemperature`: the biome's `ClimateParameters.Temperature` curve at the TOD hour,
//! blended toward the second-strongest biome by its weight. Curves: placebake `--climate`
//! (`config::DEFAULT_CLIMATE`); hour: the restored EnvSync's `environment.dateTime`, advanced as
//! TOD_Time does (baked day length and time curve) while `env.progresstime`. Weather does not
//! enter it.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use serde_json::Value;

use crate::conn::convars::ConsoleVars;
use crate::entity::saved::Restored;
use crate::math::curve::evaluate;
use crate::populate::Spawner;
use crate::sim::SimTime;

/// `Climate.climateLookup` order, `TerrainBiome.TypeToIndex`.
const BIOMES: [&str; 5] = ["Arid", "Temperate", "Tundra", "Arctic", "Jungle"];

#[derive(Resource, Debug, Clone)]
pub struct Climate {
    curves: [Vec<[f32; 4]>; 5],
    /// The EnvSync entity whose `dateTime` is the TOD clock at startup.
    env: Option<Entity>,
    /// `SimTime` at startup. Gotcha: a restored world's clock starts at vanilla's `Time.time`
    /// (`+rsf.clock`), not 0.
    start: f32,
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
            env: None,
            start: 0.0,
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
        Ok(mut c) => {
            let mut q = world.query::<(Entity, &Restored)>();
            c.env = q.iter(world).find(|(_, r)| r.0.environment.is_some()).map(|(e, _)| e);
            c.start = world.resource::<SimTime>().seconds();
            world.insert_resource(c);
            let at_start = c_env_hour(world);
            tracing::info!("climate {}: TOD hour at startup {at_start:?}", path.display());
        }
        Err(e) => tracing::warn!("climate: {}: {e}", path.display()),
    }
}

/// port: TOD_Time.Update / ApplyTimeCurve — `TOD_Sky.Cycle.Hour`: the saved clock plus the time
/// since startup, `1440 / env.daylength` linear seconds per second through the time curve
/// (about 0.47× by day). Not the 1/30 s steps nor DateTime's millisecond rounding.
fn hour(world: &World, c: &Climate) -> Option<f32> {
    let dt = world.get::<Restored>(c.env?)?.0.environment.as_ref()?.date_time;
    let vars = world.get_resource::<ConsoleVars>();
    let var = |n| vars.and_then(|v| v.get(n));
    let progress = var("env.progresstime").is_none_or(|v| v.eq_ignore_ascii_case("true"));
    let day_minutes: f32 = var("env.daylength").and_then(|v| v.parse().ok()).unwrap_or(c.day_length_minutes);
    let elapsed = if progress { world.resource::<SimTime>().seconds() - c.start } else { 0.0 };
    let linear_hours = f64::from(elapsed) * fidelity::client_clock::linear_rate(f64::from(day_minutes.max(0.01))) / 3600.0;
    let h0 = f64::from(fidelity::clock::hours_of(dt));
    Some((h0 + fidelity::client_clock::curve_step(&c.time_curve, h0, linear_hours)).rem_euclid(24.0) as f32)
}

fn c_env_hour(world: &World) -> Option<f32> {
    hour(world, world.get_resource::<Climate>()?)
}

fn index(biome_type: i32) -> usize {
    (biome_type.max(1).trailing_zeros() as usize).min(BIOMES.len() - 1)
}

/// port: Climate.GetTemperature — `None` without the curves, the TOD clock or the biome map
/// (vanilla's 15 °C then); not DeepSea.
pub fn temperature(world: &World, at: PVec3) -> Option<f32> {
    let c = world.get_resource::<Climate>()?;
    let hour = hour(world, c)?;
    let layers = world.get_resource::<Spawner>()?.layers();
    let (x, z) = (layers.normalize(at.x), layers.normalize(at.z));
    let first = layers.biome.max_type(x, z, !0);
    let second = layers.biome.max_type(x, z, !first);
    let t = layers.biome.biome(x, z, second);
    let a = evaluate(&c.curves[index(first)], hour);
    let b = evaluate(&c.curves[index(second)], hour);
    Some(a + (b - a) * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_by_biome_index() {
        let json = r#"{"Temperate": {"temperature": [[0.0, 8.0, 0.0, 0.0], [14.0, 22.0, 0.0, 0.0]]},
                       "Arctic": {"temperature": [[0.0, -35.0, 0.0, 0.0]]}}"#;
        let c = Climate::from_json(json).unwrap();
        assert_eq!(index(2), 1, "Temperate");
        assert_eq!(index(8), 3, "Arctic");
        assert_eq!(evaluate(&c.curves[index(2)], 14.0), 22.0);
        assert_eq!(evaluate(&c.curves[index(2)], 7.0), 15.0, "flat tangents: the midpoint");
        assert_eq!(evaluate(&c.curves[index(8)], 12.0), -35.0);
        assert!(c.curves[index(1)].is_empty(), "absent biome");
    }
}
