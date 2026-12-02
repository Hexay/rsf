use rsf_server::truth::prefab_comps::*;

const JSON: &str = r#"{"prefabs":[{"path":"assets/x.prefab","prefabID":7,
    "entityComponents":[{"active":true,"path":"","type":"HittableByTrains"},{"active":false,"path":"a/b","type":"EntityFlag_Toggle"}],
    "onParentSpawning":[{"active":true,"path":"","type":"TrainCar"},{"active":false,"path":"off","type":"HittableByTrains"},{"active":true,"path":"on","type":"HittableByTrains"}]}]}"#;

#[test]
fn prefab_comps_parses_lists_in_order() {
    let t = PrefabCompTable::from_json(JSON).unwrap();
    let p = t.get(7).unwrap();
    assert_eq!(p.entity_components.len(), 2);
    assert_eq!(p.entity_components[1].path, "a/b");
    assert!(!p.entity_components[1].active);
    assert_eq!(p.on_parent_spawning_all().len(), 3);
    let active: Vec<_> = p.on_parent_spawning().map(|c| (c.type_name.as_str(), c.path.as_str())).collect();
    assert_eq!(active, [("TrainCar", ""), ("HittableByTrains", "on")]);
    assert!(t.get(8).is_none());
}

#[test]
fn prefab_comps_rejects_missing_lists() {
    assert!(PrefabCompTable::from_json(r#"{"prefabs":[{"prefabID":1}]}"#).is_err());
}
