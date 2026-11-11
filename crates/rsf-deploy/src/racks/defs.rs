//! Truth racks.json (tools/truth RacksDump.cs) by item id: weapon mount configs, wearable
//! occupation masks and `blockFromMannequin`, ItemModBackpack holders.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::MountConfig;

/// An `ItemModWearable`: `targetWearable` (occupationOver, occupationUnder) and `blockFromMannequin`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wear {
    pub over: i32,
    pub under: i32,
    pub block_from_mannequin: bool,
}

#[derive(Debug, Clone, Default)]
pub struct RackTruth {
    pub mount: HashMap<i32, MountConfig>,
    pub wear: HashMap<i32, Wear>,
    pub backpack_mod: HashSet<i32>,
}

fn int(v: &Value, k: &str) -> i32 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0) as i32
}

fn ints(v: &Value, k: &str) -> Vec<i32> {
    v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_i64().map(|x| x as i32)).collect()).unwrap_or_default()
}

pub fn parse(v: &Value) -> RackTruth {
    let each = |k: &str| v.get(k).and_then(Value::as_object).into_iter().flat_map(|m| m.values());
    let mount = each("mount")
        .map(|m| {
            (int(m, "itemid"), MountConfig {
                x: int(m, "XSize"),
                y: int(m, "YSize"),
                z: int(m, "ZSize"),
                excluded: ints(m, "ExcludedRackTypes"),
                can_reload: m.get("CanReloadOnWeaponRack").and_then(Value::as_bool).unwrap_or(true),
                custom: ints(m, "CustomPositions"),
            })
        })
        .collect();
    let wear = each("wearable")
        .map(|w| {
            let block = w.get("blockFromMannequin").and_then(Value::as_bool).unwrap_or(false);
            (int(w, "itemid"), Wear { over: int(w, "over"), under: int(w, "under"), block_from_mannequin: block })
        })
        .collect();
    RackTruth { mount, wear, backpack_mod: ints(v, "backpackMod").into_iter().collect() }
}
