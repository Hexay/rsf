//! Fields ↔ state for BiofuelGenerator. Item definitions (calories, category, stack size) are
//! not in the record: truth items.json (`RSF_ITEMS`, else the installed dump) supplies them.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde_json::{Map, Value};

use super::fields::{f, i, list, put};
use crate::biofuel::{BioItem, Biofuel, Food, b, food};
use crate::graph::Io;
use crate::kind::Kind;
use rsf_vectors::format::{f32_of, f32_val};

const DEFAULT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947/items.json");
const ITEMS: &str = "inventory.itemList.*.";

/// itemid → (food, stackable).
fn items() -> &'static HashMap<i32, (Food, i32)> {
    static T: OnceLock<HashMap<i32, (Food, i32)>> = OnceLock::new();
    T.get_or_init(|| {
        let path = std::env::var("RSF_ITEMS").unwrap_or_else(|_| DEFAULT.into());
        let Some(Value::Array(a)) = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()) else { return HashMap::new() };
        a.iter()
            .filter_map(|d| {
                let id = d.get("itemid")?.as_i64()? as i32;
                let comps: Vec<Map<String, Value>> = d.get("components")?.as_array()?.iter().filter_map(|c| c.as_object().cloned()).collect();
                let cat = d.get("category").and_then(Value::as_str).unwrap_or("");
                Some((id, (food(cat, &comps), d.get("stackable")?.as_i64()? as i32)))
            })
            .collect()
    })
}

fn col<'a>(v: &'a Map<String, Value>, k: &str) -> &'a [Value] {
    list(v, &format!("{ITEMS}{k}"))
}

/// The class fields; the inventory only from a vector (truth's prefab fields have none).
pub fn read(x: &mut Biofuel, v: &Map<String, Value>) -> Result<(), String> {
    x.power_consumption = i(v, "powerConsumption").unwrap_or(x.power_consumption);
    x.process_interval = f(v, "processInterval").unwrap_or(x.process_interval);
    x.calories_per_fuel = f(v, "caloriesPerFuel").unwrap_or(x.calories_per_fuel);
    x.fuel_per_stir = i(v, "fuelPerStir").unwrap_or(x.fuel_per_stir);
    x.waste_items = list(v, "wasteItems.*.itemid").iter().filter_map(Value::as_i64).map(|n| n as i32).collect();
    x.stir_charge = f(v, "__sync_StirCharge").unwrap_or(0.0);
    x.processed_fuel = f(v, "__sync_ProcessedFuel").unwrap_or(0.0);
    x.last_process_time = f(v, "lastProcessTime").unwrap_or(0.0);
    x.stir_start_time = f(v, "stirStartTime").unwrap_or(0.0);
    x.stir_mount = v.get("StirMount").and_then(Value::as_u64);
    x.mounted = v.get("StirMount._mounted").and_then(Value::as_u64);
    let Some(ids) = v.get(&format!("{ITEMS}info.itemid")).and_then(Value::as_array) else { return Ok(()) };
    let table = items();
    if table.is_empty() {
        return Err("no items.json (RSF_ITEMS)".into());
    }
    x.fuel_stack = table.get(&x.fuel_item).map_or(x.fuel_stack, |t| t.1);
    x.items = Vec::with_capacity(ids.len());
    for (n, id) in ids.iter().enumerate() {
        let at = |k: &str| col(v, k).get(n).cloned().unwrap_or(Value::Null);
        let itemid = id.as_i64().ok_or("item id")? as i32;
        let &(food, stackable) = table.get(&itemid).ok_or(format!("item {itemid} not in items.json"))?;
        x.items.push(BioItem {
            uid: at("uid").as_u64().unwrap_or(0),
            itemid,
            amount: at("amount").as_i64().unwrap_or(0) as i32,
            position: at("position").as_i64().unwrap_or(0) as i32,
            flags: at("flags").as_i64().unwrap_or(0) as i32,
            cook_time_left: f32_of(&at("cookTimeLeft")).unwrap_or(0.0),
            stackable,
            food,
            removing: false,
        });
    }
    Ok(())
}

/// The watched `item` (position, itemid) in the generator's list.
pub fn item_index(io: &Io, id: u64, a: &Map<String, Value>) -> Result<usize, String> {
    let (pos, itemid) = (i(a, "item.position").ok_or("item.position")?, i(a, "item.info.itemid").ok_or("item.info.itemid")?);
    b(io, id).items.iter().position(|x| x.position == pos && x.itemid == itemid && !x.removing).ok_or_else(|| "watched item not in the list".into())
}

/// `OnItemAddedOrRemoved(item, added)`: an added item is in the list; a removed one has left it
/// (its flags aren't watched: a Cooking clear on it is not observed).
pub fn on_item_added_or_removed(io: &mut Io, id: u64, a: &Map<String, Value>, added: bool) -> Result<(), String> {
    if added {
        let k = item_index(io, id, a)?;
        crate::biofuel_items::on_item_added(io, id, k);
        return Ok(());
    }
    let itemid = i(a, "item.info.itemid").ok_or("item.info.itemid")?;
    let &(food, stackable) = items().get(&itemid).ok_or("item not in items.json")?;
    let mut it = BioItem { itemid, amount: i(a, "item.amount").unwrap_or(0), position: i(a, "item.position").unwrap_or(-1), stackable, food, ..Default::default() };
    crate::biofuel_items::on_item_removed(io, id, &mut it);
    Ok(())
}

/// `QueueSyncVar`'s `WarmupSyncVars` invoke, for a generator or gearbox whose sync vars changed.
pub fn queue_sync_vars(io: &mut Io) {
    let synced = |k: &Kind| match k {
        Kind::Biofuel(x) => x.synced != 0,
        Kind::FlowRestrictor { gear: Some(g), .. } => g.synced != 0,
        Kind::Tank(x) => x.synced,
        _ => false,
    };
    let ids: Vec<u64> = io.nodes.values().filter(|n| synced(&n.kind)).map(|n| n.id).collect();
    for id in ids {
        if !io.is_invoking(id, SEND_SYNC_VARS) {
            io.invokes.seed(id, SEND_SYNC_VARS);
        }
    }
}

const SEND_SYNC_VARS: &str = "SendPackedSyncVarQueue";

pub fn write(x: &Biofuel, m: &mut Map<String, Value>) {
    put(m, "__sync_StirCharge", f32_val(x.stir_charge));
    put(m, "__sync_ProcessedFuel", f32_val(x.processed_fuel));
    put(m, "lastProcessTime", f32_val(x.last_process_time));
    put(m, "stirStartTime", f32_val(x.stir_start_time));
    // Item.Remove() leaves the item in itemList until DoRemoves (position -1, amount 0)
    let col = |g: &dyn Fn(&BioItem) -> Value| Value::Array(x.items.iter().map(g).collect());
    put(m, &format!("{ITEMS}info.itemid"), col(&|it| Value::from(it.itemid)));
    put(m, &format!("{ITEMS}amount"), col(&|it| Value::from(it.amount)));
    put(m, &format!("{ITEMS}position"), col(&|it| Value::from(it.position)));
    put(m, &format!("{ITEMS}flags"), col(&|it| Value::from(it.flags)));
    put(m, &format!("{ITEMS}cookTimeLeft"), col(&|it| f32_val(it.cook_time_left)));
}
