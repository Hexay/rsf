//! `LivestockAnimal` prefab fields: what `TickNeeds` reads (`clocks::needs`) and what the stats
//! panel reports (`livestock::stats`).

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct LivestockFields {
    pub fullness_decay_rate: f32,
    pub hydration_decay_rate: f32,
    pub fullness_fill_rate: f32,
    pub hydration_fill_rate: f32,
    pub need_tick_frequency: f32,
    pub sleeping_decay_scale: f32,
    pub trough_fullness_ceiling: f32,
    pub starting_fullness: f32,
    pub starting_hydration: f32,
    /// `Age == AgeStage.Adult`.
    pub adult: bool,
    /// `IsInfant`: `Age == AgeStage.Infant`.
    pub infant: bool,
    pub time_to_grow: f32,
    pub dung_interval: f32,
    /// Item shortnames (`ItemDefinition` refs without their `item:`).
    pub dung_item: Option<String>,
    /// Cow: `MilkDef`, `MilkAmount`, `MilkCooldown`.
    pub milk: Option<(String, i32, f32)>,
    /// Cow: `MilkEffect`'s resource path.
    pub milk_effect: Option<String>,
    /// Sheep: `ShearCooldown` and `ShearItems` (shortname, amount).
    pub shear: Option<(f32, Vec<(String, f32)>)>,
    /// The serialized fields rsf-ai's members read (`Form` among them).
    pub params: rsf_ai::livestock::Params,
    /// `Species` (`livestock_specials::species_handle` of its asset ref).
    pub species: Option<rsf_ai::livestock::Species>,
}

fn item(v: Option<&Value>) -> Option<String> {
    v?.as_str()?.strip_prefix("item:").map(str::to_owned)
}

/// `None` unless the prefab is a `LivestockAnimal`; absent fields take the C# initialisers.
pub fn parse(v: &Value, chain: &[String]) -> Option<LivestockFields> {
    let f = |k: &str, d: f32| v.get(k).and_then(Value::as_f64).map_or(d, |x| x as f32);
    let shear = v.get("ShearItems").and_then(Value::as_array).map(|items| {
        let items = items.iter().filter_map(|i| Some((item(i.get("itemDef"))?, i.get("amount")?.as_f64()? as f32))).collect();
        (f("ShearCooldown", 0.0), items)
    });
    chain.iter().any(|c| c == "LivestockAnimal").then(|| LivestockFields {
        fullness_decay_rate: f("FullnessDecayRate", 0.001),
        hydration_decay_rate: f("HydrationDecayRate", 1e-5),
        fullness_fill_rate: f("FullnessFillRate", 0.004),
        hydration_fill_rate: f("HydrationFillRate", 0.25),
        need_tick_frequency: f("NeedTickFrequency", 5.0),
        sleeping_decay_scale: f("SleepingDecayScale", 0.25),
        trough_fullness_ceiling: f("TroughFullnessCeiling", 0.8),
        starting_fullness: f("StartingFullness", 0.8),
        starting_hydration: f("StartingHydration", 1.0),
        adult: v.get("Age").and_then(Value::as_str).is_none_or(|a| a == "Adult"),
        infant: v.get("Age").and_then(Value::as_str) == Some("Infant"),
        time_to_grow: f("TimeToGrow", 0.0),
        dung_interval: f("DungInterval", 0.0),
        dung_item: item(v.get("DungItem")),
        milk: item(v.get("MilkDef")).map(|i| (i, f("MilkAmount", 10.0) as i32, f("MilkCooldown", 300.0))),
        milk_effect: v.get("MilkEffect").and_then(Value::as_str).filter(|p| !p.is_empty()).map(str::to_owned),
        shear: shear.filter(|_| chain.iter().any(|c| c == "Sheep")),
        params: super::livestock_params::parse(v),
        species: v.get("Species").and_then(Value::as_str).map(super::livestock_specials::species_handle),
    })
}
