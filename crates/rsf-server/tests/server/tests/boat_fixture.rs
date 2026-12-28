//! Truth records of `boat_block`'s lab from the 26139947 dump: the station's blocker triggers, a boat's engine and anchor.

use serde_json::{Value, json};

use crate::truth::field_poses::FieldPoses;

pub(super) const ENGINE: u32 = 0x7200_0042;
/// The engine's `fuel_storage.prefab`.
pub(super) const ENGINE_FUEL: u32 = 0x7200_0043;
pub(super) const ANCHOR: u32 = 0x7200_0044;
const FUEL_PATH: &str = "assets/test/engine_fuel.prefab";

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
    BLOCKERS.map(record).to_vec()
}

pub(super) fn parts() -> [Value; 3] {
    let entity = |id: u32, path: &str, class: &str, fields: Value| {
        json!({"prefabID": id, "path": path, "type": class, "typeChain": [class, "DecayEntity", "BaseCombatEntity", "BaseEntity"], "fields": fields})
    };
    [
        entity(ENGINE, "assets/test/smallengine.prefab", "SmallEngine", json!({"startHealth": 300.0, "fuelStoragePrefab": FUEL_PATH})),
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
