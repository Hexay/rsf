//! `TrainWagonLootData`: what unloadable wagons carry (`traincars.json`, tools/truth TrainCarDump).

use serde_json::Value;

use super::trains::bits;

const LOOT_WAGON_INDEX: i32 = 1000;
const FUEL_WAGON_INDEX: i32 = 1001;

/// `TrainWagonLootData.LootOption`.
#[derive(Debug, Clone, PartialEq)]
pub struct LootOption {
    pub itemid: i32,
    pub min: i32,
    pub max: i32,
    pub weight: f32,
}

impl LootOption {
    /// port: TrainWagonLootData.GetOrePercent(LootOption,StorageContainer) — of `amount` held.
    #[crate::probe::hit]
    pub fn percent(&self, amount: i32) -> f32 {
        if self.max == 0 { 0.0 } else { (amount as f32 / self.max as f32).clamp(0.0, 1.0) }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WagonLoot {
    pub ore: Vec<LootOption>,
    pub loot: LootOption,
    pub fuel: LootOption,
}

fn option(v: &Value) -> Option<LootOption> {
    let int = |k: &str| i32::try_from(v.get(k)?.as_i64()?).ok();
    Some(LootOption { itemid: int("itemid")?, min: int("minLootAmount")?, max: int("maxLootAmount")?, weight: bits(v.get("spawnWeighting")?) })
}

/// `TrainCarUnloadableLoot.lootLayouts` (entities.json).
pub fn layouts(v: Option<&Value>) -> Vec<Vec<String>> {
    let crates = |set: &Value| set.get("crates")?.as_array().map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_owned)).collect());
    v.and_then(Value::as_array).into_iter().flatten().filter_map(crates).collect()
}

impl WagonLoot {
    pub fn from_json(j: &Value) -> Option<Self> {
        let ore: Vec<_> = j.get("oreOptions")?.as_array()?.iter().map(option).collect::<Option<_>>()?;
        (!ore.is_empty()).then_some(())?;
        Some(Self { ore, loot: option(j.get("lootWagonContent")?)?, fuel: option(j.get("fuelWagonContent")?)? })
    }

    /// port: TrainWagonLootData.GetLootOption — `value` is Random.value, drawn for ore only. The last ore stands in where
    /// vanilla's index would run past the array (a draw of exactly 1).
    #[crate::probe::hit(vector = skip("value: an FnOnce callback"))]
    pub fn get_loot_option(&self, wagon_type: &str, value: impl FnOnce() -> f32) -> Option<(i32, LootOption)> {
        match wagon_type {
            "Lootboxes" => return Some((LOOT_WAGON_INDEX, self.loot.clone())),
            "Fuel" => return Some((FUEL_WAGON_INDEX, self.fuel.clone())),
            _ => {}
        }
        let mut left = value() * self.ore.iter().fold(0.0, |n, o| n + o.weight);
        let hit = self.ore.iter().position(|o| {
            left -= o.weight;
            left < 0.0
        });
        let i = hit.unwrap_or(self.ore.len() - 1);
        Some((i32::try_from(i).ok()?, self.ore[i].clone()))
    }

    /// port: TrainWagonLootData.TryGetLootFromIndex
    #[crate::probe::hit]
    pub fn from_index(&self, index: i32) -> Option<&LootOption> {
        match index {
            LOOT_WAGON_INDEX => Some(&self.loot),
            FUEL_WAGON_INDEX => Some(&self.fuel),
            i => self.ore.get(usize::try_from(i).unwrap_or(0).min(self.ore.len() - 1)),
        }
    }
}
