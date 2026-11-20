#[test]
fn oak_b_beehive() {
    let v = serde_json::json!({
        "spawnTreeAddition": true,
        "treeAdditionPrefab": "assets/prefabs/resource/natural beehive/beehive.natural.prefab",
        "treeAdditionSpawnChance": 0.25,
        "treeAdditionSpawnPosition": {"x": 0.0, "y": 4.527, "z": 2.166},
        "treeAdditionSpawnRotation": {"x": 347.8185, "y": 0.0, "z": 0.0}
    });
    let d = rsf_server::truth::tree_fields::parse(&v).unwrap();
    assert_eq!((d.chance, d.position, d.rotation[0]), (0.25, [0.0, 4.527, 2.166], 347.8185));
    let off = serde_json::json!({"spawnTreeAddition": false, "treeAdditionPrefab": "x"});
    assert!(rsf_server::truth::tree_fields::parse(&off).is_none());
    assert!(rsf_server::truth::tree_fields::parse(&serde_json::json!({"spawnTreeAddition": true, "treeAdditionPrefab": null})).is_none());
}
