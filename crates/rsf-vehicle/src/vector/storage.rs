//! `EngineStorage.RefreshLoadoutData` vectors: the container from `this`, its parent engine
//! module, each item's kind and tier from the item table (truth items.json's `ItemModEngineItem`s).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rsf_vectors::check::Observed;
use rsf_vectors::format::f32_val;
use rsf_vectors::{Node, Vector};
use serde_json::{Map, Value};

use super::build::{engine_module, f32_of, i64_of};
use super::oracle::{VehOracle, module_fields};
use crate::engine_storage::{self, Part, PartKind, Storage};
use crate::module_engine::EngineParts;

/// itemid → (`engineItemType`, `tier`).
pub type EngineItems = HashMap<i32, (PartKind, i32)>;

/// The `ItemModEngineItem`s of a truth items.json.
pub fn load_engine_items(path: &Path) -> Result<EngineItems, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = EngineItems::new();
    for item in v.as_array().ok_or("items.json: not a list")? {
        let Some(id) = item.get("itemid").and_then(Value::as_i64) else { continue };
        let mods = item.get("components").and_then(Value::as_array).into_iter().flatten();
        for c in mods.filter(|c| c.get("$type").and_then(Value::as_str) == Some("ItemModEngineItem")) {
            let kind = c.get("engineItemType").and_then(Value::as_str).and_then(PartKind::parse);
            if let (Some(kind), Some(tier)) = (kind, c.get("tier").and_then(Value::as_i64)) {
                out.insert(id as i32, (kind, tier as i32));
            }
        }
    }
    Ok(out)
}

fn list<T>(n: &Node, k: &str, f: impl Fn(&Value) -> Option<T>) -> Result<Vec<T>, String> {
    let a = n.v.get(k).and_then(Value::as_array).ok_or_else(|| format!("{k} not recorded"))?;
    a.iter().map(|x| f(x).ok_or_else(|| format!("{k}: bad element"))).collect()
}

fn storage_of(n: &Node, items: &EngineItems) -> Result<Storage, String> {
    let f32s = |k: &str| list(n, k, rsf_vectors::format::f32_of);
    let ids = list(n, "inventory.itemList.*.info.itemid", Value::as_i64)?;
    let (amounts, conds) = (list(n, "inventory.itemList.*.amount", Value::as_i64)?, f32s("inventory.itemList.*.condition")?);
    let has = list(n, "inventory.itemList.*.hasCondition", Value::as_bool)?;
    if !ids.is_empty() && items.is_empty() {
        return Err("engine item table not loaded".into());
    }
    let parts = (0..ids.len()).map(|i| Part { engine_item: items.get(&(ids[i] as i32)).copied(), amount: amounts[i] as i32, broken: has[i] && conds[i] <= 0.0 });
    let slot = |k: &str| i64_of(n, k).map(|x| x as i32).ok_or_else(|| format!("{k} not recorded"));
    let flag = |k: &str| n.v.get(k).and_then(Value::as_bool).ok_or_else(|| format!("{k} not recorded"));
    Ok(Storage {
        id: n.id.ok_or("storage id")?,
        capacity: slot("inventory.capacity")?,
        items: parts.collect(),
        boost_slots: [slot("accelerationBoostSlots")?, slot("topSpeedBoostSlots")?, slot("fuelEconomyBoostSlots")?],
        loadout: EngineParts {
            is_usable: flag("isUsable")?,
            acceleration_boost: f32_of(n, "accelerationBoostPercent").ok_or("accelerationBoostPercent")?,
            top_speed_boost: f32_of(n, "topSpeedBoostPercent").ok_or("topSpeedBoostPercent")?,
            fuel_economy_boost: f32_of(n, "fuelEconomyBoostPercent").ok_or("fuelEconomyBoostPercent")?,
        },
    })
}

pub fn run(v: &Vector, probed: &HashSet<String>, items: &EngineItems) -> Result<Observed, String> {
    let this = v.this().ok_or("no this node")?;
    let mut s = storage_of(this, items)?;
    let parent = i64_of(this, "parentEntity.uid").and_then(|p| v.pre.node(p as u64));
    let mut module = match parent.filter(|n| n.ty == "VehicleModuleEngine") {
        Some(n) => Some(engine_module(n).ok_or("engine module fields")?),
        None => None,
    };
    let mut o = VehOracle::new(v, probed);
    engine_storage::refresh_loadout_data(&mut o, &mut s, module.as_mut());
    let mut obs = o.observe(None);
    let mut m = Map::new();
    m.insert("isUsable".into(), Value::Bool(s.loadout.is_usable));
    m.insert("accelerationBoostPercent".into(), f32_val(s.loadout.acceleration_boost));
    m.insert("topSpeedBoostPercent".into(), f32_val(s.loadout.top_speed_boost));
    m.insert("fuelEconomyBoostPercent".into(), f32_val(s.loadout.fuel_economy_boost));
    obs.nodes.insert(s.id, m);
    if let Some(e) = module {
        obs.nodes.insert(e.id, module_fields(&e));
    }
    Ok(obs)
}
