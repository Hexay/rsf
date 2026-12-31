//! Truth records of `boat_block`'s lab from the 26139947 dump: the station's blocker triggers, a boat's engine and anchor.

use serde_json::{Value, json};

use super::building_fixture::PLANNER_PATH;
use crate::truth::field_poses::FieldPoses;

pub(super) const ENGINE: u32 = 0x7200_0042;
/// The engine's `fuel_storage.prefab`.
pub(super) const ENGINE_FUEL: u32 = 0x7200_0043;
pub(super) const ANCHOR: u32 = 0x7200_0044;
const FUEL_PATH: &str = "assets/test/engine_fuel.prefab";
/// Their constructions: prefab, path, class.
pub(super) const ENGINE_DEF: (u32, &str, &str) = (ENGINE, "assets/test/smallengine.prefab", "SmallEngine");
pub(super) const ANCHOR_DEF: (u32, &str, &str) = (ANCHOR, "assets/test/anchor.prefab", "Anchor");

pub(super) fn deploying_item(id: i64, name: &str, deploys: &str) -> Value {
    json!({"itemid": id, "shortname": name, "displayName": name,"stackable": 1, "flags": "0", "itemType": "Generic", "condition": {"enabled": false, "max": 0.0},
        "components": [{"$type": "ItemModEntity", "entityPrefab": PLANNER_PATH}, {"$type": "ItemModDeployable", "entityPrefab": deploys}]})
}

/// `StationNettingPlayerTriggers`: name, centre, size, the first's z scale.
pub(super) const BLOCKERS: [(&str, [f32; 3], [f32; 3], f32); 3] = [
    ("StationNettingPlayerTrigger", [0.0, -2.289, -1.88], [5.0, 3.0, 2.0], 0.5),
    ("StationNettingPlayerTrigger2", [0.0, -1.78, -18.12], [18.0, 2.0, 33.0], 1.0),
    ("StationNettingPlayerTrigger2 (1)", [-0.458, 2.31, -0.35], [1.8, 1.0, 2.1], 1.0),
];

pub(super) fn blockers() -> Vec<Value> {
    let xyz = |v: [f32; 3]| json!({"x": v[0], "y": v[1], "z": v[2]});
    let record = |(name, center, size, z): (&str, [f32; 3], [f32; 3], f32)| {
        let (rotation, scale) = (json!({"x": 0.0, "y": 0.0, "z": 0.0, "w": 1.0}), xyz([1.0, 1.0, z]));
        json!({"$type": "TriggerPlayer", "$name": name, "$path": name, "$active": false, "$inactiveSelf": [], "$enabled": true,
            "$interestLayers": 133_120, "$layer": 18, "$position": xyz(center), "$rotation": rotation, "$lossyScale": scale,
            "$colliders": [{"$type": "BoxCollider", "enabled": true, "isTrigger": true, "center": xyz(center), "size": xyz(size),
                "rotation": rotation, "lossyScale": scale}]})
    };
    BLOCKERS.into_iter().chain([AUTO_CLOSE]).map(record).collect()
}

/// `AutoClosePlayerTrigger`, as [`BLOCKERS`].
pub(super) const AUTO_CLOSE: (&str, [f32; 3], [f32; 3], f32) = ("AutoClosePlayerTrigger", [0.0, 7.0, -18.14], [80.0, 20.0, 100.0], 1.0);

/// The components.json records of [`parts`]: bounds alone.
pub(super) fn part_bounds() -> [Value; 3] {
    let xyz = |v: [f32; 3]| json!({"x": v[0], "y": v[1], "z": v[2]});
    let record = |(id, center, extents): (u32, [f32; 3], [f32; 3])| {
        json!({"prefabID": id, "bounds": {"center": xyz(center), "extents": xyz(extents)}, "components": []})
    };
    [
        (ENGINE, [0.0, 0.8, 0.0], [0.4, 0.8, 0.65]),
        (ENGINE_FUEL, [0.0, 0.0, 0.0], [0.289_233_12, 0.164_748_36, 0.176_467_93]),
        (ANCHOR, [0.0, 0.892_130_73, 0.24], [0.8, 0.892_130_73, 1.3]),
    ]
    .map(record)
}

pub(super) fn parts() -> [Value; 3] {
    let entity = |id: u32, path: &str, class: &str, fields: Value| {
        json!({"prefabID": id, "path": path, "type": class, "typeChain": [class, "DecayEntity", "BaseCombatEntity", "BaseEntity"], "fields": fields})
    };
    [
        entity(ENGINE, "assets/test/smallengine.prefab", "SmallEngine", json!({"startHealth": 300.0, "fuelStoragePrefab": FUEL_PATH, "fuelPerSec": 0.4})),
        entity(ENGINE_FUEL, FUEL_PATH, "StorageContainer", json!({"startHealth": 100.0, "inventorySlots": 1})),
        entity(
            ANCHOR,
            "assets/test/anchor.prefab",
            "Anchor",
            json!({"startHealth": 300.0, "RaiseDuration": 3.0, "LowerDuration": 3.0, "RopeLength": 1.5, "AnchorRadius": 0.3}),
        ),
    ]
}

/// The anchor's `AnchorTestPoint`.
pub(super) fn poses() -> FieldPoses {
    let point = json!({"type": "Transform", "path": "AnchorTestPoint", "activeSelf": true, "localPosition": ["00000000", "3dac0831", "bf3b645a"],
        "localRotation": ["00000000", "3f3504f4", "80000000", "3f3504f4"], "lossyScale": ["3f800000", "3f800000", "3f800000"]});
    let all = json!({"prefabs": [{"path": "", "prefabID": ANCHOR, "fields": {"AnchorTestPoint": point}}]});
    FieldPoses::from_json(&all.to_string()).unwrap()
}
