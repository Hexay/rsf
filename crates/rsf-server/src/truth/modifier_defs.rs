//! `Modifier.ModifierType` / `ModifierSource` and `ModifierDefintion` (items.json
//! `ItemModConsumable.modifiers`).

use serde_json::Value;

/// `Modifier.ModifierType`, in declaration order (the wire's `type`).
pub struct Type;

const TYPES: [&str; 29] = [
    "Wood_Yield",
    "Ore_Yield",
    "Radiation_Resistance",
    "Radiation_Exposure_Resistance",
    "Max_Health",
    "Scrap_Yield",
    "MoveSpeed",
    "ObscureVision",
    "Warming",
    "Cooling",
    "CoreTemperatureMinAdjustment",
    "CoreTemperatureMaxAdjustment",
    "Crafting_Quality",
    "VisionCare",
    "MetabolismBooster",
    "Harvesting",
    "DigestionBoost",
    "FishingBoost",
    "Collectible_DoubleYield",
    "Farming_BetterGenes",
    "HorseGallopSpeed",
    "HorseDungProductionBoost",
    "Comfort",
    "Clotting",
    "HunterVision",
    "Radiation",
    "DigestionBoostTimeMod",
    "Hunger_Capacity",
    "LivestockHandling",
];

impl Type {
    pub const WOOD_YIELD: i32 = 0;
    pub const ORE_YIELD: i32 = 1;
    pub const SCRAP_YIELD: i32 = 5;
    pub const MOVE_SPEED: i32 = 6;
    pub const OBSCURE_VISION: i32 = 7;
    pub const WARMING: i32 = 8;
    pub const COOLING: i32 = 9;
    pub const CORE_TEMPERATURE_MIN_ADJUSTMENT: i32 = 10;
    pub const CORE_TEMPERATURE_MAX_ADJUSTMENT: i32 = 11;
    pub const METABOLISM_BOOSTER: i32 = 14;
    pub const HARVESTING: i32 = 15;
    pub const DIGESTION_BOOST: i32 = 16;
    pub const FISHING_BOOST: i32 = 17;
    pub const FARMING_BETTER_GENES: i32 = 19;
    pub const HORSE_GALLOP_SPEED: i32 = 20;
    pub const HORSE_DUNG_PRODUCTION_BOOST: i32 = 21;
    pub const COMFORT: i32 = 22;
    pub const RADIATION: i32 = 25;
    pub const DIGESTION_BOOST_TIME_MOD: i32 = 26;
    pub const HUNGER_CAPACITY: i32 = 27;
    pub const LIVESTOCK_HANDLING: i32 = 28;

    pub fn parse(v: &Value) -> Option<i32> {
        match v {
            Value::String(s) => TYPES.iter().position(|t| t == s).map(|i| i as i32),
            v => v.as_i64().map(|n| n as i32),
        }
    }
}

/// `Modifier.ModifierSource`.
pub struct Source;

const SOURCES: [&str; 5] = ["Tea", "Dart", "Interaction", "NegativeEffect", "MedicalSyringe"];

impl Source {
    pub const TEA: i32 = 0;
    pub const DART: i32 = 1;
    pub const INTERACTION: i32 = 2;
    pub const NEGATIVE_EFFECT: i32 = 3;
    pub const MEDICAL_SYRINGE: i32 = 4;

    /// port: Modifier.HasNegativeSource
    #[crate::probe::hit(vector = skip("associated fn"))]
    pub fn negative(source: i32) -> bool {
        source == Self::DART || source == Self::NEGATIVE_EFFECT
    }

    pub fn parse(v: &Value) -> Option<i32> {
        match v {
            Value::String(s) => SOURCES.iter().position(|t| t == s).map(|i| i as i32),
            v => v.as_i64().map(|n| n as i32),
        }
    }
}

/// `ModifierDefintion`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModifierDef {
    pub kind: i32,
    pub source: i32,
    pub value: f32,
    pub duration: f32,
}

/// A `List<ModifierDefintion>` as the truth dump writes it; unknown names are skipped.
pub fn parse_defs(list: Option<&Value>) -> Vec<ModifierDef> {
    let f = |d: &Value, k: &str| d.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    list.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| {
            Some(ModifierDef {
                kind: Type::parse(d.get("type")?)?,
                source: Source::parse(d.get("source")?)?,
                value: f(d, "value"),
                duration: f(d, "duration"),
            })
        })
        .collect()
}
