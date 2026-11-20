use rsf_server::truth::debris::*;
use serde_json::Value;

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
