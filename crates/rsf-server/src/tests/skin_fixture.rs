//! Wall skins as the game ships them: the skin root has no collider, its `full` conditional model
//! (a `ModelConditionTest_Wall`) carries it — conditional.json and variant prefab names for the
//! building fixture.

use serde_json::{Value, json};

use crate::building::skin::ConditionalDefs;
use crate::truth::StringPool;

pub const GRADES: [&str; 3] = ["twig", "wood", "stone"];

pub fn wall_skin(grade: &str) -> String {
    format!("assets/prefabs/building core/wall/wall.{grade}.prefab")
}

pub fn wall_full(grade: &str) -> String {
    format!("assets/prefabs/building core/wall/wall.{grade}.full.prefab")
}

/// The variant prefabs' names, for the fixture's string pool.
pub fn names() -> Vec<String> {
    GRADES.iter().map(|g| wall_full(g)).collect()
}

pub fn conditional(pool: &StringPool) -> ConditionalDefs {
    let skins: Vec<Value> = GRADES
        .iter()
        .map(|g| {
            json!({"skin": wall_skin(g), "models": [{
                "name": format!("ConditionalModel:wall.{g}/full"), "prefab": wall_full(g), "onServer": true,
                "position": {"x": 0.0, "y": 0.0, "z": 0.0}, "rotation": {"x": 0.0, "y": 0.0, "z": 0.0, "w": 1.0},
                "conditions": [{"$type": "ModelConditionTest_Wall"}]}]})
        })
        .collect();
    ConditionalDefs::from_json(&Value::Array(skins), pool)
}
