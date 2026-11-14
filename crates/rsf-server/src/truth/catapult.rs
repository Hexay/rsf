//! `Catapult` fields (entities.json: `fireEffects`, `dryFireEffectPrefab`) and the boulder item's
//! `ItemModCatapultBoulder` (items.json). The muzzle's local pose is components.json's
//! `CatapultNodes.muzzle` (`truth::components` named poses).

use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CatapultFields {
    /// `fireEffects`: (item shortname, effect path or `None` for an invalid ref).
    pub fire_effects: Vec<(String, Option<String>)>,
    pub dry_fire_effect: Option<String>,
}

pub fn parse(v: &Value, chain: &[String]) -> Option<CatapultFields> {
    if !chain.iter().any(|c| c == "Catapult") {
        return None;
    }
    let effects = v.get("fireEffects").and_then(Value::as_array).into_iter().flatten();
    Some(CatapultFields {
        fire_effects: effects
            .filter_map(|e| {
                let item = e.get("item")?.as_str()?;
                let item = item.strip_prefix("item:").unwrap_or(item).to_owned();
                Some((item, e.get("effectPrefab").and_then(Value::as_str).map(str::to_owned)))
            })
            .collect(),
        dry_fire_effect: v.get("dryFireEffectPrefab").and_then(Value::as_str).map(str::to_owned),
    })
}

/// `ItemModCatapultBoulder.ProjectileSettings`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoulderShot {
    pub prefab: u32,
    pub count: i32,
    pub gravity_modifier: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CatapultBoulder {
    pub shots: Vec<BoulderShot>,
    pub spread_angle: f32,
}

pub fn parse_boulder(components: &[serde_json::Map<String, Value>], prefabs: &super::Prefabs) -> Option<CatapultBoulder> {
    let c = components.iter().find(|c| c.get("$type").and_then(Value::as_str) == Some("ItemModCatapultBoulder"))?;
    let settings = c.get("projectileSettings").and_then(Value::as_array).into_iter().flatten();
    Some(CatapultBoulder {
        shots: settings
            .filter_map(|s| {
                Some(BoulderShot {
                    prefab: prefabs.id_of(s.get("prefab")?.as_str()?)?,
                    count: s.get("count")?.as_i64()? as i32,
                    gravity_modifier: s.get("gravityModifier")?.as_f64()? as f32,
                })
            })
            .collect(),
        spread_angle: c.get("spreadAngle").and_then(Value::as_f64).unwrap_or(6.0) as f32,
    })
}
