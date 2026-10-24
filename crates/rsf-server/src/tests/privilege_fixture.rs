//! The tool cupboard added to the building fixture: data/privilege_fixture.json holds the
//! 26139947 dump's `cupboard.tool.deployed` construction and its placebake record (trimmed of
//! guide fields); its entity record and the `cupboard.tool` item are synthetic.

use serde_json::{Value, json};

pub const CUPBOARD: u32 = 2_476_970_476;
pub const CUPBOARD_ITEM: i32 = -97_956_382;
const DATA: &str = include_str!("data/privilege_fixture.json");
const PLANNER_PATH: &str = "assets/prefabs/tools/planner/building_planner.entity.prefab";

/// Appends the cupboard's construction and bake records to the fixture.
pub fn merge(f: &mut Value) {
    let p: Value = serde_json::from_str(DATA).unwrap();
    for (a, b) in [("truth", "constructions"), ("bake", "prefabs")] {
        let extra = p[a][b].as_array().unwrap().clone();
        f[a][b].as_array_mut().unwrap().extend(extra);
    }
}

/// The cupboard's entities.json record (a `BuildingPrivlidge` storage of 29 slots), the
/// `cupboard.tool` item, and wood/stones as `Resources` (upkeep counts only those).
pub fn patch_truth(files: &mut [String]) {
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    for r in e.iter_mut().filter(|r| r["prefabID"] == CUPBOARD) {
        r["typeChain"] = json!([
            "BuildingPrivlidge",
            "StorageContainer",
            "DecayEntity",
            "BaseCombatEntity",
            "BaseEntity"
        ]);
        r["fields"] = json!({"startHealth": 100.0, "inventorySlots": 29,
                             "panelName": "toolcupboard", "isLootable": true});
    }
    files[1] = Value::Array(e).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    for i in items.iter_mut() {
        if i["shortname"] == "wood" || i["shortname"] == "stones" {
            i["category"] = json!("Resources");
        }
    }
    let path = "assets/prefabs/deployable/tool cupboard/cupboard.tool.deployed.prefab";
    items.push(
        json!({"itemid": CUPBOARD_ITEM, "shortname": "cupboard.tool", "stackable": 1,
        "flags": "0", "itemType": "Generic", "category": "Items",
        "condition": {"enabled": true, "max": 100.0},
        "components": [{"$type": "ItemModEntity", "entityPrefab": PLANNER_PATH},
                       {"$type": "ItemModDeployable", "entityPrefab": path}]}),
    );
    files[3] = Value::Array(items).to_string();
}
