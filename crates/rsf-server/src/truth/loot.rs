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
    /// `onlyWithLoadoutNamed`, empty for any: only `HumanNPC.ApplyLoot` asks it.
    pub only_with_loadout: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LootTable {
    pub definition: Option<LootSpawn>,
    pub slots: Vec<LootSlot>,
    /// `ScarecrowNPC.bonusLootSlots`: a soul-released scarecrow's extra corpse loot.
    pub bonus_slots: Vec<LootSlot>,
    /// `RespawnableLootFridge.reducedLootSpawnSlots` (its `fullLootSpawnSlots` are `slots`).
    pub reduced_slots: Vec<LootSlot>,
    pub max_definitions_to_spawn: i32,
    pub scrap_amount: i32,
    pub min_refresh: f32,
    pub max_refresh: f32,
    pub initial_loot_spawn: bool,
    pub destroy_on_empty: bool,
    /// `SpawnType` ROADSIDE or TOWN: PopulateLoot rolls each item's found condition.
    pub found_condition: bool,
    /// `Workbench.experimentalItems`: each `subSpawn`'s first item, unfiltered.
    pub experimental: Vec<String>,
}

fn experimental(loot: &Value) -> Vec<String> {
    let Some(sub) = loot.pointer("/experimentalItems/subSpawn").and_then(Value::as_array) else { return Vec::new() };
    let first = |e: &Value| e.pointer("/category/items/0/itemDef").and_then(Value::as_str).map(|r| ref_name(r).to_owned());
    sub.iter().map(|e| first(e).unwrap_or_default()).collect()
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

/// The server's `Era` (`server.era`): `None`, the default. Every item is allowed in it
/// (`ItemDefinition.IsAllowedInEra`), so only era lists filter.
const SERVER_ERA: &str = "None";

/// An `eras` / `restrictedEras` list admits the server's era: empty, or naming it.
fn era_allowed(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_array).is_none_or(|a| a.is_empty() || a.iter().any(|e| e.as_str() == Some(SERVER_ERA)))
}

impl LootSpawn {
    /// `LootSpawn.HasAnySpawns` (after the filters).
    fn has_any_spawns(&self) -> bool {
        !self.sub.is_empty() || !self.items.is_empty()
    }
}

/// `LootSpawn` as `EnsureFilterUpdated` leaves it: sub-entries with a category that has spawns
/// and admits the era (`allowedSubSpawn`).
pub(super) fn spawn(v: &Value) -> LootSpawn {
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
                    let c = e.get("category").filter(|c| c.is_object() && era_allowed(e, "restrictedEras"))?;
                    let c = spawn(c);
                    c.has_any_spawns().then(|| (num(e, "weight") as i32, num(e, "extraSpawns") as i32, c))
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

fn only_with_loadout(slot: &Value) -> String {
    slot.get("onlyWithLoadoutNamed").and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// `LootSpawnSlot`s; one whose `eras` leave out the server's is skipped (`FillLoot`).
fn slots(loot: &Value, key: &str) -> Vec<LootSlot> {
    let Some(a) = loot.get(key).and_then(Value::as_array) else { return Vec::new() };
    a.iter()
        .filter(|s| era_allowed(s, "eras"))
        .filter_map(|s| {
            Some(LootSlot {
                definition: spawn(s.get("definition").filter(|d| d.is_object())?),
                number_to_spawn: num(s, "numberToSpawn") as i32,
                probability: num(s, "probability"),
                only_with_loadout: only_with_loadout(s),
            })
        })
        .collect()
}

impl LootTables {
    /// Gen2 prefab `id`'s `State_Dead.LootSpawnSlots`. gen2.json names each definition; its tree is
    /// the one a loot.json table holds under that name. `StartRagdoll` asks no `eras`.
    pub(super) fn add_dead(&mut self, id: u32, dead: &Value) -> Result<(), String> {
        let Some(refs) = dead.get("LootSpawnSlots").and_then(Value::as_array).filter(|a| !a.is_empty()) else { return Ok(()) };
        let slot = |s: &Value| {
            let name = ref_name(s.get("definition").and_then(Value::as_str).unwrap_or_default());
            let definition = self.named(name).cloned().ok_or_else(|| format!("no LootSpawn {name} in loot.json"))?;
            Ok(LootSlot {
                definition,
                number_to_spawn: num(s, "numberToSpawn") as i32,
                probability: num(s, "probability"),
                only_with_loadout: only_with_loadout(s),
            })
        };
        let slots = refs.iter().map(slot).collect::<Result<_, String>>()?;
        self.0.insert(id, LootTable { slots, ..Default::default() });
        Ok(())
    }

    fn named(&self, name: &str) -> Option<&LootSpawn> {
        fn within<'a>(s: &'a LootSpawn, name: &str) -> Option<&'a LootSpawn> {
            if s.name == name { Some(s) } else { s.sub.iter().find_map(|(_, _, c)| within(c, name)) }
        }
        self.0.values().find_map(|t| t.definition.iter().chain(t.slots.iter().map(|s| &s.definition)).find_map(|d| within(d, name)))
    }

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
            let reduced_slots = slots(&loot, "reducedLootSpawnSlots");
            let slots = [slots(&loot, "LootSpawnSlots"), slots(&loot, "fullLootSpawnSlots")].concat();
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
                    reduced_slots,
                    max_definitions_to_spawn: num(&rec, "maxDefinitionsToSpawn") as i32,
                    scrap_amount: num(&rec, "scrapAmount") as i32,
                    min_refresh: num(&rec, "minSecondsBetweenRefresh"),
                    max_refresh: num(&rec, "maxSecondsBetweenRefresh"),
                    initial_loot_spawn: b("initialLootSpawn", true),
                    destroy_on_empty: b("destroyOnEmpty", true),
                    experimental: experimental(&loot),
                    found_condition: matches!(rec.get("spawnType").and_then(Value::as_str), Some("ROADSIDE" | "TOWN")),
                },
            );
        }
        Ok(Self(out))
    }
}
