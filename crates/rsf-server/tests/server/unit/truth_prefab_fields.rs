use rsf_physics::{quat, v3};
use rsf_server::truth::field_poses::*;
use rsf_server::truth::prefab_base::PrefabBaseFields;

#[test]
fn clothing_movements() {
    use rsf_server::truth::clothing_movement::*;
    let j = r#"{"assets":{"ClothingMovementProperties:DivingFinsMovement":{"speedReduction":0.0,"waterSpeedBonus":0.25},
        "ClothingMovementProperties:HeavyArmorMovement_Chest":{"speedReduction":0.05,"waterSpeedBonus":0.0}}}"#;
    let c = ClothingMovements::from_json(j).unwrap();
    assert_eq!(c.get("ClothingMovementProperties:DivingFinsMovement"), Some(ClothingMovement { speed_reduction: 0.0, water_speed_bonus: 0.25 }));
    assert_eq!(c.get("ClothingMovementProperties:HeavyArmorMovement_Chest").unwrap().speed_reduction, 0.05);
    assert!(c.get("ClothingMovementProperties:Other").is_none());
}

#[test]
fn prefab_base_fields() {
    let j = r#"{"prefabs":[{"path":"w.prefab","prefabID":7,"fields":{"enableSaving":false,"syncPosition":true,"parentBone":0}}]}"#;
    let b = PrefabBaseFields::from_json(j).unwrap();
    assert!(!b.enable_saving(7));
    assert!(b.sync_position(7));
    assert_eq!(b.field(7, "parentBone").and_then(|v| v.as_u64()), Some(0));
    // absent prefab: the C# initializers
    assert!(b.enable_saving(8));
    assert!(!b.sync_position(8));
}

#[test]
fn field_poses_plain_and_array() {
    let one = r#"["3f800000","3f800000","3f800000"]"#;
    let zero = r#"["00000000","00000000","00000000"]"#;
    let id = r#"["00000000","00000000","00000000","3f800000"]"#;
    let j = format!(
        r#"{{"prefabs":[{{"path":"e.prefab","prefabID":3,"fields":{{
        "engineWorldCol":{{"type":"BoxCollider","collider":"BoxCollider","path":"engine","activeSelf":true,"localPosition":{one},"localRotation":{id},"lossyScale":{one},"center":{zero},"size":["40000000","40000000","40000000"]}},
        "WaterResourceLocation":{{"type":"Transform","path":"pump/loc","activeSelf":false,"localPosition":{zero},"localRotation":{id},"lossyScale":{one}}},
        "points":[null,{{"type":"Transform","path":"p","activeSelf":true,"localPosition":{one},"localRotation":{id},"lossyScale":{one}}}]}}}}]}}"#
    );
    let f = FieldPoses::from_json(&j).unwrap();
    let e = f.get(3, "engineWorldCol").unwrap();
    assert_eq!((e.position, e.rotation), (v3(1.0, 1.0, 1.0), quat(0.0, 0.0, 0.0, 1.0)));
    assert_eq!(e.shape, FieldShape::Box { center: v3(0.0, 0.0, 0.0), size: v3(2.0, 2.0, 2.0) });
    let w = f.get(3, "WaterResourceLocation").unwrap();
    assert_eq!((w.kind.as_str(), w.active_self, &w.shape), ("Transform", false, &FieldShape::None));
    assert_eq!(f.all(3, "points").len(), 2);
    assert!(f.all(3, "points")[0].is_none());
    assert!(f.get(3, "missing").is_none());
    assert!(f.all(4, "points").is_empty());
}
