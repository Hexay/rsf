//! `clothingmovement.json` (tools/truth ClothingMovementDump): the ClothingMovementProperties assets
//! ItemModWearables reference, keyed as items.json's `movementProperties` value
//! (`ClothingMovementProperties:<name>`).

use std::collections::HashMap;

use serde_json::Value;

use crate::Error;

pub const CLOTHING_MOVEMENT_FILE: &str = "clothingmovement.json";

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ClothingMovement {
    pub speed_reduction: f32,
    pub water_speed_bonus: f32,
}

#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Default)]
pub struct ClothingMovements {
    by_ref: HashMap<String, ClothingMovement>,
}

impl ClothingMovements {
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let bad = |m: &str| format!("clothingmovement: {m}");
        let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
        let f = |a: &Value, k: &str| a[k].as_f64().unwrap_or(0.0) as f32;
        let by_ref = v["assets"]
            .as_object()
            .ok_or_else(|| bad("no assets"))?
            .iter()
            .map(|(k, a)| (k.clone(), ClothingMovement { speed_reduction: f(a, "speedReduction"), water_speed_bonus: f(a, "waterSpeedBonus") }))
            .collect();
        Ok(ClothingMovements { by_ref })
    }

    /// The asset an `ItemModWearable.movementProperties` reference names.
    pub fn get(&self, reference: &str) -> Option<ClothingMovement> {
        self.by_ref.get(reference).copied()
    }
}
