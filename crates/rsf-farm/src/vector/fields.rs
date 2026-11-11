//! Vector node fields (vanilla names, probe encodings) ↔ [`Growable`] / [`Planter`].

use rsf_vectors::format::{f32_of, f32_val};
use serde_json::{Map, Value};

use crate::cache::TimeCached;
use crate::genes::{Gene, Genes};
use crate::model::{Growable, Planter};

type V = Map<String, Value>;

fn f(v: &V, k: &str) -> Result<f32, String> {
    v.get(k).and_then(f32_of).ok_or(format!("field {k}"))
}

fn i(v: &V, k: &str) -> Result<i64, String> {
    v.get(k).and_then(Value::as_i64).ok_or(format!("field {k}"))
}

fn b(v: &V, k: &str) -> Result<bool, String> {
    v.get(k).and_then(Value::as_bool).ok_or(format!("field {k}"))
}

fn id(v: &V, k: &str) -> Option<u64> {
    v.get(k).and_then(Value::as_u64).filter(|x| *x != 0)
}

fn pos(v: &V) -> Result<[f32; 3], String> {
    let a = v.get("transform.position").and_then(Value::as_array).filter(|a| a.len() == 3).ok_or("transform.position")?;
    Ok([0, 1, 2].map(|k| f32_of(&a[k]).unwrap_or(0.0)))
}

fn ints(v: &V, k: &str) -> Result<Vec<i64>, String> {
    v.get(k).and_then(Value::as_array).ok_or(format!("field {k}"))?.iter().map(|x| x.as_i64().ok_or(format!("{k} item"))).collect()
}

/// A `TimeCachedValue` field set; `None` when the cache is null (or the record lacks it).
fn cache(v: &V, name: &str, cooldown: f32, range: f32) -> Option<TimeCached> {
    let k = |s: &str| format!("{name}.{s}");
    Some(TimeCached {
        refresh_cooldown: cooldown,
        refresh_random_range: range,
        cached: v.get(&k("cachedValue")).and_then(f32_of)?,
        cooldown: v.get(&k("cooldown")).and_then(f32_of)?,
        has_run: v.get(&k("hasRun")).and_then(Value::as_bool)?,
        force_next_run: v.get(&k("forceNextRun")).and_then(Value::as_bool)?,
    })
}

fn put_cache(m: &mut V, name: &str, c: &Option<TimeCached>) {
    let (cv, cd, hr, fr) = match c {
        Some(c) => (f32_val(c.cached), f32_val(c.cooldown), Value::Bool(c.has_run), Value::Bool(c.force_next_run)),
        None => (Value::Null, Value::Null, Value::Null, Value::Null),
    };
    m.insert(format!("{name}.cachedValue"), cv);
    m.insert(format!("{name}.cooldown"), cd);
    m.insert(format!("{name}.hasRun"), hr);
    m.insert(format!("{name}.forceNextRun"), fr);
}

const BACKING: [&str; 10] = ["State", "Age", "LightQuality", "GroundQuality", "WaterQuality", "WaterConsumption", "Fertilized", "TemperatureQuality", "OverallQuality", "Yield"];

fn backing(name: &str) -> String {
    format!("<{name}>k__BackingField")
}

pub fn growable(v: &V) -> Result<Growable, String> {
    let mut g = Growable::new(i(v, "prefabID")? as u32, pos(v)?, id(v, "parentEntity.uid"));
    g.planter = id(v, "planter");
    g.flags = i(v, "flags")? as i32;
    g.health = f(v, "health")?;
    g.dead = i(v, "lifestate")? != 0;
    g.destroyed = b(v, "IsDestroyed")?;
    g.under_water = b(v, "underWater")?;
    g.seasons = i(v, "seasons")? as i32;
    g.harvests = i(v, "harvests")? as i32;
    g.terrain_type_value = f(v, "terrainTypeValue")?;
    g.yield_pool = f(v, "yieldPool")?;
    g.stage_age = f(v, "stageAge")?;
    g.state = i(v, &backing("State"))? as i32;
    g.age = f(v, &backing("Age"))?;
    g.light_quality = f(v, &backing("LightQuality"))?;
    g.ground_quality = f(v, &backing("GroundQuality"))?;
    g.water_quality = f(v, &backing("WaterQuality"))?;
    g.water_consumption = f(v, &backing("WaterConsumption"))?;
    g.fertilized = b(v, &backing("Fertilized"))?;
    g.temperature_quality = f(v, &backing("TemperatureQuality"))?;
    g.overall_quality = f(v, &backing("OverallQuality"))?;
    g.yield_ = f(v, &backing("Yield"))?;
    let (types, prev) = (ints(v, "Genes.Genes.*.Type")?, ints(v, "Genes.Genes.*.PreviousType")?);
    if types.len() != 6 || prev.len() != 6 {
        return Err("genes".into());
    }
    g.genes = Genes(std::array::from_fn(|k| Gene { ty: types[k] as i32, previous: prev[k] as i32 }));
    g.sun = cache(v, "sunExposure", 30.0, 5.0);
    g.art_light = cache(v, "artificialLightExposure", 60.0, 5.0);
    g.art_temp = cache(v, "artificialTemperatureExposure", 60.0, 5.0);
    Ok(g)
}

pub fn growable_fields(g: &Growable) -> V {
    let mut m = V::new();
    m.insert("underWater".into(), Value::Bool(g.under_water));
    m.insert("seasons".into(), Value::from(g.seasons));
    m.insert("harvests".into(), Value::from(g.harvests));
    m.insert("terrainTypeValue".into(), f32_val(g.terrain_type_value));
    m.insert("yieldPool".into(), f32_val(g.yield_pool));
    m.insert("planter".into(), g.planter.map_or(Value::Null, Value::from));
    m.insert("stageAge".into(), f32_val(g.stage_age));
    let vals = [
        Value::from(g.state),
        f32_val(g.age),
        f32_val(g.light_quality),
        f32_val(g.ground_quality),
        f32_val(g.water_quality),
        f32_val(g.water_consumption),
        Value::Bool(g.fertilized),
        f32_val(g.temperature_quality),
        f32_val(g.overall_quality),
        f32_val(g.yield_),
    ];
    for (n, x) in BACKING.iter().zip(vals) {
        m.insert(backing(n), x);
    }
    m.insert("health".into(), f32_val(g.health));
    m.insert("lifestate".into(), Value::from(i32::from(g.dead)));
    m.insert("IsDestroyed".into(), Value::Bool(g.destroyed));
    m.insert("Genes.Genes.*.Type".into(), Value::from(g.genes.0.iter().map(|x| x.ty).collect::<Vec<_>>()));
    m.insert("Genes.Genes.*.PreviousType".into(), Value::from(g.genes.0.iter().map(|x| x.previous).collect::<Vec<_>>()));
    put_cache(&mut m, "sunExposure", &g.sun);
    put_cache(&mut m, "artificialLightExposure", &g.art_light);
    put_cache(&mut m, "artificialTemperatureExposure", &g.art_temp);
    m
}

pub fn planter(v: &V, is_static: bool) -> Result<Planter, String> {
    let mut p = Planter::new(i(v, "prefabID")? as u32, pos(v)?, i(v, "soilSaturationMax")? as i32, is_static);
    p.soil_saturation = i(v, "soilSaturation")? as i32;
    p.children = v.get("children").and_then(Value::as_array).ok_or("children")?.iter().map(|c| c.as_u64().unwrap_or(0)).collect();
    p.destroyed = b(v, "IsDestroyed")?;
    p.last_splash_network_update = f(v, "lastSplashNetworkUpdate")?;
    p.last_rain_check = f(v, "lastRainCheck")?;
    p.sun = cache(v, "sunExposure", 30.0, 5.0);
    p.art_light = cache(v, "artificialLightExposure", 60.0, 5.0);
    p.plant_temp = cache(v, "plantTemperature", 20.0, 5.0);
    p.plant_art_temp = cache(v, "plantArtificalTemperature", 60.0, 5.0);
    let names = v.get("inventory.itemList.*.info.shortname").and_then(Value::as_array).cloned().unwrap_or_default();
    let amounts = ints(v, "inventory.itemList.*.amount").unwrap_or_default();
    let slots = ints(v, "inventory.itemList.*.position").unwrap_or_default();
    for (k, n) in names.iter().enumerate() {
        if n.as_str() == Some("fertilizer") {
            p.fertilizer.push((slots.get(k).copied().unwrap_or(0) as i32, amounts.get(k).copied().unwrap_or(0) as i32));
        }
    }
    p.fertilizer.sort();
    Ok(p)
}

pub fn planter_fields(p: &Planter) -> V {
    let mut m = V::new();
    m.insert("soilSaturation".into(), Value::from(p.soil_saturation));
    m.insert("soilSaturationMax".into(), Value::from(p.soil_saturation_max));
    // 0 = a child not yet spawned (no net id; the record's null)
    let kids = p.children.iter().map(|&c| if c == 0 { Value::Null } else { Value::from(c) });
    m.insert("children".into(), Value::Array(kids.collect()));
    m.insert("IsDestroyed".into(), Value::Bool(p.destroyed));
    m.insert("lastSplashNetworkUpdate".into(), f32_val(p.last_splash_network_update));
    m.insert("lastRainCheck".into(), f32_val(p.last_rain_check));
    put_cache(&mut m, "sunExposure", &p.sun);
    put_cache(&mut m, "artificialLightExposure", &p.art_light);
    put_cache(&mut m, "plantTemperature", &p.plant_temp);
    put_cache(&mut m, "plantArtificalTemperature", &p.plant_art_temp);
    m
}
