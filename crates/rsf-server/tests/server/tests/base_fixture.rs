//! Base-life content added to the building fixture: data/base_fixture.json holds build
//! 26139947's records for the boxes, furnace, campfire, bag and bed (building.json + placement
//! bake, guide fields trimmed), the locks, the wooden door, the deployer and hammer entities, the
//! items they use (ore, fragments, charcoal, wood, keys, chicken), their pooled names, and
//! placebake's `--extra` (lock deployables, the key blueprint). `tools`: regenerate with the
//! scratch script recorded in docs/server/BASE.md § Tests.

use serde_json::{Value, json};

pub const WOODBOX: u32 = 1_560_881_570;
pub const LARGE_BOX: u32 = 2_206_646_561;
pub const FURNACE: u32 = 2_931_042_549;
pub const CAMPFIRE: u32 = 4_160_694_184;
pub const BAG: u32 = 159_326_486;
pub const BED: u32 = 3_928_883_189;
pub const CODE_LOCK: u32 = 3_518_824_735;
pub const KEY_LOCK: u32 = 2_106_860_026;
pub const METAL_ORE: i32 = -4_031_221;
pub const METAL_FRAGMENTS: i32 = 69_511_070;
pub const CHARCOAL: i32 = -1_938_052_175;
pub const DOOR_KEY: i32 = -1_112_793_865;

const DATA: &str = include_str!("data/base_fixture.json");

fn data() -> Value {
    serde_json::from_str(DATA).unwrap()
}

/// Appends the deployables' construction and bake records to the fixture.
pub fn merge(f: &mut Value) {
    let d = data();
    for (a, b) in [("truth", "constructions"), ("bake", "prefabs")] {
        let extra = d[a][b].as_array().unwrap().clone();
        f[a][b].as_array_mut().unwrap().extend(extra);
    }
}

fn replace_by(list: &mut Vec<Value>, key: &str, records: &[Value]) {
    for r in records {
        list.retain(|x| x[key] != r[key]);
        list.push(r.clone());
    }
}

/// A fixture's `pool` (lowercase name → pooled id) into truth file 0, stringpool.json.
pub fn pool_names(files: &mut [String], names: &Value) {
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    for (k, v) in names.as_object().unwrap() {
        pool["byName"][k] = v.clone();
    }
    files[0] = pool.to_string();
}

/// The real entity, bounds, item and pooled-name records over the synthetic ones.
pub fn patch_truth(files: &mut [String]) {
    let d = data();
    pool_names(files, &d["pool"]);
    pool_names(files, &json!({"gametip.showtoast_translated": 0x7100_0001u32}));
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    replace_by(&mut e, "prefabID", d["entities"].as_array().unwrap());
    files[1] = Value::Array(e).to_string();
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    let list = c["prefabs"].as_array_mut().unwrap();
    replace_by(list, "prefabID", d["components"].as_array().unwrap());
    let campfire = list.iter_mut().find(|p| p["prefabID"] == CAMPFIRE).unwrap();
    campfire["$rootScale"] = json!({"x": 1.0, "y": 1.0, "z": 1.0});
    campfire["components"].as_array_mut().unwrap().extend(super::heat_triggers::campfire());
    files[2] = c.to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    replace_by(&mut items, "shortname", d["items"].as_array().unwrap());
    files[3] = Value::Array(items).to_string();
}

/// placebake `--extra`'s defs.
pub fn extra(items: &crate::truth::ItemDefinitions) -> crate::base::defs::BaseDefs {
    crate::base::defs::BaseDefs::parse(&data()["extra"].to_string(), items).unwrap()
}
