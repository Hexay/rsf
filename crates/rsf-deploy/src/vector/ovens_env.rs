//! The ovens vectors' [`OvenEnv`]: item definitions from out/truth/26139947/items.json (cook,
//! compost and burn mods, mod order for a new item's `cookTimeLeft`), the clock and `Random` state
//! from `pre`, invokes per node, `IOEntity.IsPowered` from the record.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

use rsf_vectors::format::f32_of;
use rsf_vectors::{Trace, Vector};
use serde_json::Value;

use super::oracle::{Oracle, UNRECORDED};
use crate::env::Env;
use crate::ovens::{BurnInfo, CookInfo, ItemInfo, Oven, OvenEnv, OvenItem};
use crate::rng::UnityRandom;

/// An item definition: the ovens' view and a new item's `cookTimeLeft` / `fuel`.
#[derive(Debug, Clone, Copy)]
pub struct Def {
    pub info: ItemInfo,
    pub created_cook_time: f32,
}

/// `Server.composterUpdateInterval` (default; the vectors record it).
const COMPOSTER_UPDATE_INTERVAL: f32 = 300.0;

pub fn defs() -> &'static HashMap<i32, Def> {
    static DB: OnceLock<HashMap<i32, Def>> = OnceLock::new();
    DB.get_or_init(load)
}

fn load() -> HashMap<i32, Def> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947/items.json");
    let Ok(text) = std::fs::read_to_string(path) else { return HashMap::new() };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&text) else { return HashMap::new() };
    let ids: HashMap<String, i32> = items
        .iter()
        .filter_map(|i| Some((i.get("shortname")?.as_str()?.to_string(), i.get("itemid")?.as_i64()? as i32)))
        .collect();
    let item_ref = |c: &Value, k: &str| c.get(k).and_then(Value::as_str).and_then(|s| ids.get(s.strip_prefix("item:")?).copied());
    let f = |c: &Value, k: &str, d: f32| c.get(k).and_then(Value::as_f64).map_or(d, |x| x as f32);
    let fertilizer = ids.get("fertilizer").copied();
    let mut out = HashMap::new();
    for i in &items {
        let Some(id) = i.get("itemid").and_then(Value::as_i64) else { continue };
        let comps = i.get("components").and_then(Value::as_array).cloned().unwrap_or_default();
        let comp = |t: &str| comps.iter().find(|c| c.get("$type").and_then(Value::as_str) == Some(t));
        let cookable = comp("ItemModCookable").map(|c| CookInfo {
            become_on_cooked: item_ref(c, "becomeOnCooked"),
            cook_time: f(c, "cookTime", 30.0),
            amount_of_become: f(c, "amountOfBecome", 1.0),
            low_temp: f(c, "lowTemp", 0.0) as i32,   // as-ok: JSON decode
            high_temp: f(c, "highTemp", 0.0) as i32, // as-ok: JSON decode
            set_cooking_flag: c.get("setCookingFlag").and_then(Value::as_bool) == Some(true),
        });
        let fert = comp("ItemModCompostable").map(|c| f(c, "TotalFertilizerProduced", 0.2));
        let compostable = fert.map(|amount| CookInfo {
            become_on_cooked: fertilizer,
            cook_time: 300.0,
            amount_of_become: amount,
            low_temp: 29,
            high_temp: 31,
            set_cooking_flag: false,
        });
        let burnable = comp("ItemModBurnable").map(|c| BurnInfo {
            fuel_amount: f(c, "fuelAmount", 10.0),
            byproduct_item: item_ref(c, "byproductItem"),
            byproduct_amount: f(c, "byproductAmount", 1.0) as i32, // as-ok: JSON decode
            byproduct_chance: f(c, "byproductChance", 0.5),
        });
        let composts = fert.is_some_and(|x| x > 0.0);
        let order: Vec<String> = i.get("itemModOrder").and_then(Value::as_array).into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect();
        let created_cook_time = order.iter().fold(0.0, |t, m| match m.as_str() {
            "ItemModCookable" => cookable.map_or(t, |c| c.cook_time),
            "ItemModCompostable" if composts => COMPOSTER_UPDATE_INTERVAL,
            _ => t,
        });
        let info = ItemInfo {
            stackable: i.get("stackable").and_then(Value::as_i64).unwrap_or(1) as i32,
            cookable,
            compostable,
            burnable,
            cycles: cookable.is_some() || composts,
        };
        out.insert(id as i32, Def { info, created_cook_time });
    }
    out
}

/// `_materialOutputCache[t]` holds `itemid`.
pub fn material_output(t: f32, itemid: i32) -> bool {
    defs().values().flat_map(|d| [d.info.cookable, d.info.compostable]).flatten().any(|c| c.can_be_cooked_at(t) && c.become_on_cooked == Some(itemid))
}

pub struct OvenOracle<'a> {
    pub o: Oracle<'a>,
    pub v: &'a Vector,
    pub inv: BTreeMap<u64, BTreeSet<String>>,
    pub rng: UnityRandom,
    next_uid: u64,
}

impl<'a> OvenOracle<'a> {
    pub fn new(v: &'a Vector, probed: &HashSet<String>) -> Self {
        let inv = v.pre.nodes.iter().filter_map(|n| Some((n.id?, n.inv.iter().flatten().cloned().collect()))).collect();
        let rng = UnityRandom { s: v.pre.rng.map_or([0; 4], |s| s.map(|x| x as u32)) };
        Self { o: Oracle::new(v, probed), v, inv, rng, next_uid: 1 << 40 }
    }
}

fn skip(why: &str) -> ! {
    std::panic::panic_any(format!("{UNRECORDED}{why}"))
}

impl Env for OvenOracle<'_> {
    fn can_build(&mut self, _player: u64) -> bool {
        skip("BasePlayer.CanBuild")
    }

    fn trace(&mut self) -> Option<&mut Trace> {
        Some(&mut self.o.trace)
    }

    fn answer(&mut self, f: &str) -> Option<Value> {
        self.o.answer(f)
    }
}

impl OvenEnv for OvenOracle<'_> {
    fn item_info(&mut self, itemid: i32) -> Option<ItemInfo> {
        if defs().is_empty() {
            skip("out/truth/26139947/items.json (task truth)");
        }
        defs().get(&itemid).map(|d| d.info)
    }

    fn is_material_output(&mut self, temperature: f32, itemid: i32) -> bool {
        material_output(temperature, itemid)
    }

    fn create_item(&mut self, itemid: i32, amount: i32) -> OvenItem {
        self.next_uid += 1;
        let d = defs().get(&itemid).copied();
        OvenItem {
            uid: self.next_uid,
            itemid,
            amount,
            position: 0,
            fuel: d.and_then(|d| d.info.burnable).map_or(0.0, |b| b.fuel_amount),
            cook_time_left: d.map_or(0.0, |d| d.created_cook_time),
            ..Default::default()
        }
    }

    fn drop_item(&mut self, _oven: &Oven, _item: OvenItem) {}

    fn random_value(&mut self) -> f32 {
        self.rng.value()
    }

    fn random_range(&mut self, min: f32, max: f32) -> f32 {
        self.rng.range(min, max)
    }

    fn now(&mut self) -> f32 {
        match self.v.pre.clk.as_ref().and_then(|c| f32_of(&c.0)) {
            Some(t) => t,
            None => skip("clock"),
        }
    }

    /// The recorded call when direct, else the IO child's `Reserved8` (IsPowered's flag) in `pre`.
    fn is_powered(&mut self, io: u64) -> bool {
        // gotcha: the IO's pre flags first; a generated input keeps the source record's stale answer
        if let Some(f) = self.v.pre.node(io).and_then(|n| n.v.get("flags")).and_then(Value::as_i64) {
            return f & 0x10000 != 0;
        }
        self.answer("IOEntity.IsPowered").and_then(|v| v.as_bool()).unwrap_or_else(|| skip("IOEntity.IsPowered"))
    }

    fn always_on_enabled(&mut self) -> bool {
        self.v.pre.s.get("ConVar.Creative.alwaysOnEnabled").and_then(Value::as_bool).unwrap_or(false)
    }

    fn invoke(&mut self, oven: &Oven, method: &'static str, _delay: f32) {
        self.inv.entry(oven.id).or_default().insert(method.to_string());
    }
}
