//! `DecayEntity.DebrisPositions`: where a dead decay entity drops its debris, prefab-local.

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DebrisPosition {
    pub position: [f32; 3],
    /// Euler degrees.
    pub rotation: [f32; 3],
    pub drop_to_terrain: bool,
}

fn vec3(v: Option<&Value>) -> [f32; 3] {
    let c = |k: &str| v.and_then(|o| o.get(k)).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    [c("x"), c("y"), c("z")]
}

/// The prefab's `DebrisPositions`, in order; empty when it has none.
pub fn positions(fields: &Value) -> Vec<DebrisPosition> {
    fields
        .get("DebrisPositions")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |a| {
            a.iter()
                .map(|p| DebrisPosition {
                    position: vec3(p.get("Position")),
                    rotation: vec3(p.get("Rotation")),
                    drop_to_terrain: p.get("dropToTerrain").and_then(Value::as_bool).unwrap_or(false),
                })
                .collect()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_foundations_debris_positions() {
        let v: Value = serde_json::from_str(
            r#"{"DebrisPositions": [{"Position": {"x": 1.5, "y": 0.0, "z": 0.0}, "Rotation": {"x": 0.0, "y": 90.0, "z": 0.0}, "dropToTerrain": true}]}"#,
        )
        .unwrap();
        let want = DebrisPosition { position: [1.5, 0.0, 0.0], rotation: [0.0, 90.0, 0.0], drop_to_terrain: true };
        assert_eq!(positions(&v), [want]);
        assert!(positions(&serde_json::json!({"DebrisPositions": []})).is_empty());
    }
}
