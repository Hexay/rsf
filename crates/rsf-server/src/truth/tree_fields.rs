//! `TreeEntity`'s tree addition fields (`gather::tree_addition`).

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct TreeAdditionDef {
    pub prefab: String,
    pub chance: f32,
    /// Tree-local position and Euler degrees.
    pub position: [f32; 3],
    pub rotation: [f32; 3],
}

/// `None` unless `spawnTreeAddition` with a prefab.
pub fn parse(v: &Value) -> Option<TreeAdditionDef> {
    if !v.get("spawnTreeAddition").and_then(Value::as_bool).unwrap_or(false) {
        return None;
    }
    let prefab = v.get("treeAdditionPrefab").and_then(Value::as_str).filter(|s| !s.is_empty())?;
    let f = |o: &Value, k: &str, d: f32| o.get(k).and_then(Value::as_f64).map_or(d, |x| x as f32);
    let v3 = |k: &str| v.get(k).map_or([0.0; 3], |o| [f(o, "x", 0.0), f(o, "y", 0.0), f(o, "z", 0.0)]);
    Some(TreeAdditionDef {
        prefab: prefab.to_owned(),
        chance: f(v, "treeAdditionSpawnChance", 0.1),
        position: v3("treeAdditionSpawnPosition"),
        rotation: v3("treeAdditionSpawnRotation"),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn oak_b_beehive() {
        let v = serde_json::json!({
            "spawnTreeAddition": true,
            "treeAdditionPrefab": "assets/prefabs/resource/natural beehive/beehive.natural.prefab",
            "treeAdditionSpawnChance": 0.25,
            "treeAdditionSpawnPosition": {"x": 0.0, "y": 4.527, "z": 2.166},
            "treeAdditionSpawnRotation": {"x": 347.8185, "y": 0.0, "z": 0.0}
        });
        let d = super::parse(&v).unwrap();
        assert_eq!((d.chance, d.position, d.rotation[0]), (0.25, [0.0, 4.527, 2.166], 347.8185));
        let off = serde_json::json!({"spawnTreeAddition": false, "treeAdditionPrefab": "x"});
        assert!(super::parse(&off).is_none());
        assert!(super::parse(&serde_json::json!({"spawnTreeAddition": true, "treeAdditionPrefab": null})).is_none());
    }
}
