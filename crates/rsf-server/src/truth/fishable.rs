//! `ItemModFishable` and the bait half of `ItemModCompostable` (items.json).

use serde::Deserialize;

/// `WaterBody.FishingTag`.
pub mod tag {
    pub const MOON_POOL: i32 = 1;
    pub const RIVER: i32 = 2;
    pub const OCEAN: i32 = 4;
    pub const SWAMP: i32 = 8;
    pub const DEEP_SEA: i32 = 0x10;
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Fishable {
    #[serde(default)]
    pub can_be_fished: bool,
    #[serde(default)]
    pub is_junk: bool,
    #[serde(default)]
    pub strain_modifier: f32,
    #[serde(default)]
    pub move_multiplier: f32,
    #[serde(default)]
    pub reel_in_speed_multiplier: f32,
    #[serde(default)]
    pub catch_wait_time_multiplier: f32,
    #[serde(default)]
    pub minimum_bait_level: f32,
    #[serde(default)]
    pub maximum_bait_level: f32,
    #[serde(default)]
    pub minimum_water_depth: f32,
    #[serde(default)]
    pub maximum_water_depth: f32,
    #[serde(default)]
    pub chance: f32,
    /// The flags' names, or `-1` for any water.
    #[serde(default)]
    required_tag: String,
}

impl Fishable {
    pub fn required_tag(&self) -> i32 {
        self.required_tag.split(',').map(|t| tag_value(t.trim())).fold(0, |a, b| a | b)
    }
}

fn tag_value(name: &str) -> i32 {
    match name {
        "MoonPool" => tag::MOON_POOL,
        "River" => tag::RIVER,
        "Ocean" => tag::OCEAN,
        "Swamp" => tag::SWAMP,
        "DeepSea" => tag::DEEP_SEA,
        n => n.parse().unwrap_or(0),
    }
}

/// `ItemModCompostable.BaitValue` / `MaxBaitStack`.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Bait {
    pub bait_value: f32,
    pub max_bait_stack: i32,
}

/// The item's component of `class`, read as `T`.
pub(super) fn component<T: serde::de::DeserializeOwned>(
    components: &[serde_json::Map<String, serde_json::Value>],
    class: &str,
) -> Option<T> {
    let c = components.iter().find(|c| c.get("$type").and_then(serde_json::Value::as_str) == Some(class))?;
    serde_json::from_value(serde_json::Value::Object(c.clone())).inspect_err(|e| tracing::error!("items.json: {class}: {e}")).ok()
}
