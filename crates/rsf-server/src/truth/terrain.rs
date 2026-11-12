//! terrain.json: `TerrainMeta.Physics.materials` and `TerrainMeta.Config.WaterMaterial` by
//! `GetNameLower` (`ColliderEx.GetMaterialAt`'s answers for the terrain and no collider).

use serde_json::Value;

pub const FILE: &str = "terrain.json";

#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Default)]
pub struct TerrainMaterials {
    /// By splat index (`TerrainPhysics.GetMaterial`: `materials[GetSplatMaxIndex(pos)]`).
    pub splat: Vec<String>,
    pub water: String,
}

impl TerrainMaterials {
    pub fn from_json(text: &str) -> Result<Self, crate::Error> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
        let names = |k: &str| v[k].as_array().map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect::<Vec<_>>());
        Ok(TerrainMaterials {
            splat: names("splatMaterials").ok_or_else(|| format!("{FILE}: no splatMaterials"))?,
            water: v["waterMaterial"].as_str().unwrap_or_default().to_owned(),
        })
    }
}
