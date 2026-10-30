//! loot.json: each loot-holding prefab's `LootSpawn` tree (`lootDefinition` or `LootSpawnSlots`)
//! with the LootContainer settings, keyed by prefab id.

use std::collections::HashMap;

use bevy_ecs::prelude::Resource;
use serde_json::Value;

use super::Prefabs;
use super::fields::ref_name;
use crate::Error;

/// `ItemAmountRanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct RangedItem {
    pub item: String,
    pub amount: f32,
    pub max_amount: f32,
}

/// `LootSpawn` with its `subSpawn` entries (`Entry { category, weight, extraSpawns }`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LootSpawn {
    pub name: String,
    pub items: Vec<RangedItem>,
    pub sub: Vec<(i32, i32, LootSpawn)>,
}

/// `LootContainer.LootSpawnSlot`.
#[derive(Debug, Clone, PartialEq)]
pub struct LootSlot {
    pub definition: LootSpawn,
    pub number_to_spawn: i32,
    pub probability: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LootTable {
    pub definition: Option<LootSpawn>,
    pub slots: Vec<LootSlot>,
    /// `ScarecrowNPC.bonusLootSlots`: a soul-released scarecrow's extra corpse loot.
    pub bonus_slots: Vec<LootSlot>,
    pub max_definitions_to_spawn: i32,
    pub scrap_amount: i32,
    pub min_refresh: f32,
    pub max_refresh: f32,
    pub initial_loot_spawn: bool,
    pub destroy_on_empty: bool,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct LootTables(pub HashMap<u32, LootTable>);

fn num(v: &Value, k: &str) -> f32 {
    match v.get(k) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0) as f32,
        Some(Value::String(s)) => s.parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn spawn(v: &Value) -> LootSpawn {
    let items = v
        .get("items")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|i| {
                    Some(RangedItem {
                        item: ref_name(i.get("itemDef")?.as_str()?).to_owned(),
                        amount: num(i, "amount"),
                        max_amount: num(i, "maxAmount"),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let sub = v
        .get("subSpawn")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|e| {
                    let c = e.get("category").filter(|c| c.is_object())?;
                    Some((
                        num(e, "weight") as i32,
                        num(e, "extraSpawns") as i32,
                        spawn(c),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    LootSpawn {
        name: v
            .get("$name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        items,
        sub,
    }
}

fn slots(loot: &Value, key: &str) -> Vec<LootSlot> {
    let Some(a) = loot.get(key).and_then(Value::as_array) else { return Vec::new() };
    a.iter()
        .filter_map(|s| {
            Some(LootSlot {
                definition: spawn(s.get("definition").filter(|d| d.is_object())?),
                number_to_spawn: num(s, "numberToSpawn") as i32,
                probability: num(s, "probability"),
            })
        })
        .collect()
}

impl LootTables {
    pub fn from_json(json: &str, prefabs: &Prefabs) -> Result<Self, Error> {
        let list: Vec<Value> = serde_json::from_str(json).map_err(|e| format!("loot.json: {e}"))?;
        let mut out = HashMap::new();
        for rec in list {
            let Some(id) = rec
                .get("prefab")
                .and_then(Value::as_str)
                .and_then(|p| prefabs.id_of(p))
            else {
                continue;
            };
            let loot = rec.get("loot").cloned().unwrap_or_default();
            let bonus_slots = slots(&loot, "bonusLootSlots");
            let slots = slots(&loot, "LootSpawnSlots");
            let b = |k: &str, d: bool| rec.get(k).and_then(Value::as_bool).unwrap_or(d);
            out.insert(
                id,
                LootTable {
                    definition: loot
                        .get("lootDefinition")
                        .filter(|d| d.is_object())
                        .map(spawn),
                    slots,
                    bonus_slots,
                    max_definitions_to_spawn: num(&rec, "maxDefinitionsToSpawn") as i32,
                    scrap_amount: num(&rec, "scrapAmount") as i32,
                    min_refresh: num(&rec, "minSecondsBetweenRefresh"),
                    max_refresh: num(&rec, "maxSecondsBetweenRefresh"),
                    initial_loot_spawn: b("initialLootSpawn", true),
                    destroy_on_empty: b("destroyOnEmpty", true),
                },
            );
        }
        Ok(Self(out))
    }
}
