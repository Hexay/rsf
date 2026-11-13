//! Climate's weather getters. `WeatherState` here is only `WeatherOverrides` (the `weather.*`
//! convars, ≥ 0 overrides): the seeded preset fade (`Climate.Update`) is not modelled, so an
//! unset convar reads 0. DeepSea portals are not modelled either.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::populate::Spawner;

/// `WeatherState.<field>` as the override convar `weather.<name>` sets it (0 when unset).
fn state(world: &World, name: &str) -> f32 {
    let vars = world.get_resource::<crate::conn::convars::ConsoleVars>();
    let v = vars.and_then(|v| v.get(name)).and_then(|v| v.parse::<f32>().ok()).unwrap_or(-1.0);
    v.max(0.0)
}

/// `TerrainMeta.BiomeMap.GetBiome(pos, mask)` (0 without a map).
fn biome(world: &World, at: PVec3, mask: i32) -> f32 {
    world.get_resource::<Spawner>().map_or(0.0, |sp| {
        let l = sp.layers();
        l.biome.biome(l.normalize(at.x), l.normalize(at.z), mask)
    })
}

/// port: Climate.GetFog — `WeatherState.Atmosphere.Fogginess`.
#[crate::probe::hit]
pub fn fog(world: &World, _at: PVec3) -> f32 {
    state(world, "weather.fog")
}

/// port: Climate.GetRain — less over arid ground, none over arctic.
#[crate::probe::hit]
pub fn rain(world: &World, at: PVec3) -> f32 {
    let rain = state(world, "weather.rain");
    if rain == 0.0 {
        return 0.0;
    }
    let (t, arctic) = (biome(world, at, 1), biome(world, at, 8));
    let lerp = (1.0 + (0.5 - 1.0) * f64::from(t.clamp(0.0, 1.0))) as f32;
    (f64::from(rain) * f64::from(lerp) * (1.0 - f64::from(arctic))) as f32
}

/// port: Climate.GetSnow — the rain over arctic ground.
#[crate::probe::hit]
pub fn snow(world: &World, at: PVec3) -> f32 {
    let rain = state(world, "weather.rain");
    if rain == 0.0 {
        return 0.0;
    }
    rain * biome(world, at, 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WaterCatcher.CollectWater's recorded Climate callees (io-kinetic, weather.fog 0.4 /
    /// weather.rain 0.6, temperate ground).
    #[test]
    fn collect_water_callees() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/vectors/io-kinetic/WaterCatcher.CollectWater.jsonl");
        let text = std::fs::read_to_string(path).unwrap();
        let mut world = World::new();
        let var = |n: &str, v: &str| format!(r#"{{"fullName":"{n}","current":"{v}","type":"Single","flags":[],"variable":true}}"#);
        let json = format!("[{},{}]", var("weather.fog", "0.4"), var("weather.rain", "0.6"));
        world.insert_resource(crate::conn::convars::ConsoleVars::from_json(&json).unwrap());
        let mut n = 0;
        for line in text.lines() {
            for (f, pos, ret) in callees(&serde_json::from_str(line).unwrap()) {
                let at = rsf_physics::v3(pos[0], pos[1], pos[2]);
                let got = match f.as_str() {
                    "Climate.GetFog" => fog(&world, at),
                    "Climate.GetRain" => rain(&world, at),
                    "Climate.GetSnow" => snow(&world, at),
                    _ => continue,
                };
                assert_eq!(got.to_bits(), ret, "{f} at {pos:?}");
                n += 1;
            }
        }
        assert!(n >= 6, "{n} climate callees");
    }

    fn bits(v: &serde_json::Value) -> u32 {
        u32::from_str_radix(v.as_str().unwrap().trim_start_matches("0x"), 16).unwrap()
    }

    fn callees(v: &serde_json::Value) -> Vec<(String, [f32; 3], u32)> {
        let mut out = Vec::new();
        let mut stack = vec![v];
        while let Some(v) = stack.pop() {
            match v {
                serde_json::Value::Object(m) => {
                    if let (Some(f), Some(p), Some(r)) = (m.get("fn").and_then(|f| f.as_str()), m.get("args").and_then(|a| a.get("position")), m.get("ret"))
                        && f.starts_with("Climate.")
                    {
                        let p: Vec<f32> = p.as_array().unwrap().iter().map(|x| f32::from_bits(bits(x))).collect();
                        out.push((f.to_string(), [p[0], p[1], p[2]], bits(r)));
                    }
                    stack.extend(m.values());
                }
                serde_json::Value::Array(a) => stack.extend(a),
                _ => {}
            }
        }
        out
    }
}
