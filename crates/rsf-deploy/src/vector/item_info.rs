//! What the racks vectors read of an item definition (out/truth/26139947 items.json, racks.json):
//! backpack flag/mod, Attire, blockFromMannequin; mount configs and wearable masks; a Mannequin prefab's pose count.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde_json::Value;

use crate::racks::defs::{self, RackTruth};

#[derive(Debug, Clone, Copy, Default)]
pub struct Info {
    pub backpack: bool,
    pub backpack_mod: bool,
    pub attire: bool,
    pub block_from_mannequin: bool,
}

pub(super) fn read(name: &str) -> Option<Value> {
    let path = format!("{}/../../out/truth/26139947/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

pub fn info(itemid: i32) -> Option<Info> {
    static DB: OnceLock<HashMap<i32, Info>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut out = HashMap::new();
        for i in read("items.json").as_ref().and_then(Value::as_array).into_iter().flatten() {
            let Some(id) = i.get("itemid").and_then(Value::as_i64) else { continue };
            let comps = i.get("components").and_then(Value::as_array).cloned().unwrap_or_default();
            let comp = |t: &str| comps.iter().find(|c| c.get("$type").and_then(Value::as_str) == Some(t));
            out.insert(id as i32, Info {
                backpack: i.get("flags").and_then(Value::as_str).is_some_and(|f| f.contains("Backpack")),
                backpack_mod: comp("ItemModBackpack").is_some(),
                attire: i.get("category").and_then(Value::as_str) == Some("Attire"),
                block_from_mannequin: comp("ItemModWearable").and_then(|w| w.get("blockFromMannequin")?.as_bool()).unwrap_or(false),
            });
        }
        out
    })
    .get(&itemid)
    .copied()
}

/// A Mannequin prefab's `AvailablePoses.Length` (entities.json): a prefab value, so the loader never takes it from the
/// recorded array, whose unrecorded elements the old tap wrote as nulls (rsf_vectors::lost drops them).
pub fn mannequin_poses(prefab_id: u64) -> Option<i32> {
    static DB: OnceLock<HashMap<u64, i32>> = OnceLock::new();
    DB.get_or_init(|| {
        let ents = read("entities.json");
        let poses = |e: &Value| Some((e.get("prefabID")?.as_u64()?, e.get("fields")?.get("AvailablePoses")?.as_array()?.len() as i32));
        ents.as_ref().and_then(Value::as_array).into_iter().flatten().filter_map(poses).collect()
    })
    .get(&prefab_id)
    .copied()
}

/// racks.json; `None` without the dump (the vectors then skip).
pub fn truth() -> Option<&'static RackTruth> {
    static DB: OnceLock<Option<RackTruth>> = OnceLock::new();
    DB.get_or_init(|| read("racks.json").map(|v| defs::parse(&v))).as_ref()
}
