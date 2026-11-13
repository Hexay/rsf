//! `PlantProperties` per growable prefab, from truth `plants.json` (tools/truth/src/PlantDump.cs).

use std::collections::BTreeMap;

use serde_json::Value;

pub const SEED: i32 = 0;
pub const CROSSBREED: i32 = 3;
pub const MATURE: i32 = 4;
pub const DYING: i32 = 7;
const STATES: [&str; 8] = ["Seed", "Seedling", "Sapling", "Crossbreed", "Mature", "Fruiting", "Ripe", "Dying"];

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stage {
    pub next_state: i32,
    pub life_length: f32,
    pub health: f32,
    pub resources: f32,
    pub yield_: f32,
    pub ignore_conditions: bool,
}

impl Stage {
    pub fn life_length_seconds(&self) -> f32 {
        self.life_length * 60.0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GeneWeight {
    pub base: f32,
    pub slots: [f32; 6],
    pub cross_breeding: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlantProperties {
    pub name: String,
    pub stages: [Stage; 8],
    pub time_of_day_happiness: Vec<[f32; 4]>,
    pub temperature_happiness: Vec<[f32; 4]>,
    pub temperature_water_requirement_multiplier: Vec<[f32; 4]>,
    pub fruit_visual_scale_curve: Vec<[f32; 4]>,
    pub max_seasons: i32,
    pub water_intake: f32,
    pub optimal_light_quality: f32,
    pub optimal_water_quality: f32,
    pub optimal_ground_quality: f32,
    pub optimal_temperature_quality: f32,
    /// `Genes.Weights` by `GeneType`; `None` = no gene properties (GenerateRandom does nothing).
    pub genes: Option<[GeneWeight; 5]>,
    /// Item shortnames.
    pub pickup_item: Option<String>,
    pub remove_dying_item: Option<String>,
    pub seed_item: Option<String>,
    pub clone_item: Option<String>,
    pub pickup_multiplier: i32,
    pub max_harvests: i32,
    pub disappear_after_harvest: bool,
    pub base_clone_count: i32,
    pub base_market_value: i32,
    pub pick_effect: Option<String>,
    pub remove_dying_effect: Option<String>,
    pub cross_breed_effect: Option<String>,
}

/// Growable prefab id → its properties.
#[derive(Debug, Default)]
pub struct Plants {
    pub by_prefab: BTreeMap<u32, PlantProperties>,
    /// Prefab id → path.
    pub paths: BTreeMap<u32, String>,
    /// Prefab id → its `RandomItemDispenser` (truth components.json, [`Plants::add_dispensers`]).
    pub dispensers: BTreeMap<u32, Dispenser>,
}

/// `RandomItemDispenser`: `Chances` (shortname, amount, chance) in order, `OnlyAwardOne`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dispenser {
    pub chances: Vec<(String, i32, f32)>,
    pub only_award_one: bool,
}

impl Plants {
    /// The growables' `RandomItemDispenser`s from truth components.json (`prefabs[].components[]`).
    pub fn add_dispensers(&mut self, components: &Value) {
        for p in components.get("prefabs").and_then(Value::as_array).into_iter().flatten() {
            let Some(id) = p.get("prefabID").and_then(Value::as_u64).map(|x| x as u32) else { continue };
            if !self.by_prefab.contains_key(&id) {
                continue;
            }
            let comps = p.get("components").and_then(Value::as_array).into_iter().flatten();
            for c in comps.filter(|c| c.get("$type").and_then(Value::as_str) == Some("RandomItemDispenser")) {
                let chances = c.get("Chances").and_then(Value::as_array).into_iter().flatten();
                let chances = chances
                    .filter_map(|k| Some((s(k, "Item")?, i(k, "Amount").ok()?, f(k, "Chance").ok()?)))
                    .collect();
                let only_award_one = c.get("OnlyAwardOne").and_then(Value::as_bool).unwrap_or(true);
                self.dispensers.insert(id, Dispenser { chances, only_award_one });
            }
        }
    }

    pub fn get(&self, prefab: u32) -> Option<&PlantProperties> {
        self.by_prefab.get(&prefab)
    }

    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&v)
    }

    pub fn parse(v: &Value) -> Result<Self, String> {
        let props = v.get("properties").and_then(Value::as_object).ok_or("plants.json: no properties")?;
        let mut parsed = BTreeMap::new();
        for (name, p) in props {
            parsed.insert(name.clone(), properties(name, p).map_err(|e| format!("plants.json {name}: {e}"))?);
        }
        let mut out = Plants::default();
        for (path, rec) in v.get("prefabs").and_then(Value::as_object).ok_or("plants.json: no prefabs")? {
            let id = rec.get("prefabID").and_then(Value::as_u64).ok_or("prefabID")? as u32;
            let name = rec.get("properties").and_then(Value::as_str).ok_or("properties")?;
            out.by_prefab.insert(id, parsed.get(name).cloned().ok_or(format!("{path}: no properties {name}"))?);
            out.paths.insert(id, path.clone());
        }
        Ok(out)
    }
}

fn f(p: &Value, k: &str) -> Result<f32, String> {
    p.get(k).and_then(Value::as_f64).map(|x| x as f32).ok_or_else(|| k.to_string())
}

fn i(p: &Value, k: &str) -> Result<i32, String> {
    p.get(k).and_then(Value::as_i64).map(|x| x as i32).ok_or_else(|| k.to_string())
}

fn b(p: &Value, k: &str) -> Result<bool, String> {
    p.get(k).and_then(Value::as_bool).ok_or_else(|| k.to_string())
}

/// `item:<shortname>` / a path / null.
fn s(p: &Value, k: &str) -> Option<String> {
    let v = p.get(k)?.as_str()?;
    Some(v.strip_prefix("item:").unwrap_or(v).to_string())
}

fn curve(p: &Value, k: &str) -> Result<Vec<[f32; 4]>, String> {
    let keys = p.get(k).and_then(Value::as_array).ok_or_else(|| k.to_string())?;
    keys.iter()
        .map(|key| {
            let a = key.as_array().filter(|a| a.len() == 4).ok_or(format!("{k} key"))?;
            let mut out = [0f32; 4];
            for (o, x) in out.iter_mut().zip(a) {
                // Newtonsoft writes ±Infinity as strings
                *o = match x {
                    Value::String(s) if s == "Infinity" => f32::INFINITY,
                    Value::String(s) if s == "-Infinity" => f32::NEG_INFINITY,
                    Value::String(s) if s == "NaN" => f32::NAN,
                    _ => x.as_f64().ok_or(format!("{k} key value"))? as f32,
                };
            }
            Ok(out)
        })
        .collect()
}

pub fn state_index(name: &str) -> Option<i32> {
    STATES.iter().position(|s| *s == name).map(|x| x as i32)
}

fn stage(p: &Value) -> Result<Stage, String> {
    let next = p.get("nextState").ok_or("nextState")?;
    let next_state = match next {
        Value::String(n) => state_index(n).ok_or(format!("state {n}"))?,
        _ => next.as_i64().ok_or("nextState")? as i32,
    };
    Ok(Stage {
        next_state,
        life_length: f(p, "lifeLength")?,
        health: f(p, "health")?,
        resources: f(p, "resources")?,
        yield_: f(p, "yield")?,
        ignore_conditions: b(p, "IgnoreConditions")?,
    })
}

fn genes(p: &Value) -> Result<Option<[GeneWeight; 5]>, String> {
    let Some(w) = p.get("Genes").and_then(|g| g.get("Weights")).and_then(Value::as_array) else {
        return Ok(None);
    };
    let mut out = [GeneWeight::default(); 5];
    for (o, g) in out.iter_mut().zip(w) {
        o.base = f(g, "BaseWeight")?;
        o.cross_breeding = f(g, "CrossBreedingWeight")?;
        let slots = g.get("SlotWeights").and_then(Value::as_array).ok_or("SlotWeights")?;
        for (s, x) in o.slots.iter_mut().zip(slots) {
            *s = x.as_f64().ok_or("slot weight")? as f32;
        }
    }
    Ok(Some(out))
}

fn properties(name: &str, p: &Value) -> Result<PlantProperties, String> {
    let st = p.get("stages").and_then(Value::as_array).ok_or("stages")?;
    let mut stages = [Stage::default(); 8];
    for (o, s) in stages.iter_mut().zip(st) {
        *o = stage(s)?;
    }
    Ok(PlantProperties {
        name: name.to_string(),
        stages,
        time_of_day_happiness: curve(p, "timeOfDayHappiness")?,
        temperature_happiness: curve(p, "temperatureHappiness")?,
        temperature_water_requirement_multiplier: curve(p, "temperatureWaterRequirementMultiplier")?,
        fruit_visual_scale_curve: curve(p, "fruitVisualScaleCurve")?,
        max_seasons: i(p, "MaxSeasons")?,
        water_intake: f(p, "WaterIntake")?,
        optimal_light_quality: f(p, "OptimalLightQuality")?,
        optimal_water_quality: f(p, "OptimalWaterQuality")?,
        optimal_ground_quality: f(p, "OptimalGroundQuality")?,
        optimal_temperature_quality: f(p, "OptimalTemperatureQuality")?,
        genes: genes(p)?,
        pickup_item: s(p, "pickupItem"),
        remove_dying_item: s(p, "removeDyingItem"),
        seed_item: s(p, "SeedItem"),
        clone_item: s(p, "CloneItem"),
        pickup_multiplier: i(p, "pickupMultiplier")?,
        max_harvests: i(p, "maxHarvests")?,
        disappear_after_harvest: b(p, "disappearAfterHarvest")?,
        base_clone_count: i(p, "BaseCloneCount")?,
        base_market_value: i(p, "BaseMarketValue")?,
        pick_effect: s(p, "pickEffect"),
        remove_dying_effect: s(p, "removeDyingEffect"),
        cross_breed_effect: s(p, "CrossBreedEffect"),
    })
}
