//! `LivestockAnimal` prefab fields `TickNeeds` reads (`clocks::needs`).

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LivestockFields {
    pub fullness_decay_rate: f32,
    pub hydration_decay_rate: f32,
    pub fullness_fill_rate: f32,
    pub hydration_fill_rate: f32,
    pub need_tick_frequency: f32,
    pub sleeping_decay_scale: f32,
    pub trough_fullness_ceiling: f32,
}

/// `None` unless the prefab is a `LivestockAnimal`; absent fields take the C# initialisers.
pub fn parse(v: &Value, chain: &[String]) -> Option<LivestockFields> {
    let f = |k: &str, d: f32| v.get(k).and_then(Value::as_f64).map_or(d, |x| x as f32);
    chain.iter().any(|c| c == "LivestockAnimal").then(|| LivestockFields {
        fullness_decay_rate: f("FullnessDecayRate", 0.001),
        hydration_decay_rate: f("HydrationDecayRate", 1e-5),
        fullness_fill_rate: f("FullnessFillRate", 0.004),
        hydration_fill_rate: f("HydrationFillRate", 0.25),
        need_tick_frequency: f("NeedTickFrequency", 5.0),
        sleeping_decay_scale: f("SleepingDecayScale", 0.25),
        trough_fullness_ceiling: f("TroughFullnessCeiling", 0.8),
    })
}
