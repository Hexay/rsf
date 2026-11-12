//! `EngineStorage`: an engine module's parts container → `isUsable` and the three boost
//! percents (`RefreshLoadoutData`), which the module's performance fractions read.

use crate::env::{Env, traced};
use crate::module_engine::{self, EngineModule, EngineParts};

/// `EngineStorage.EngineItemTypes`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    Crankshaft,
    Carburetor,
    SparkPlug,
    Piston,
    Valve,
}

impl PartKind {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "Crankshaft" => Self::Crankshaft,
            "Carburetor" => Self::Carburetor,
            "SparkPlug" => Self::SparkPlug,
            "Piston" => Self::Piston,
            "Valve" => Self::Valve,
            _ => return None,
        })
    }

    /// port: EngineItemTypeEx.BoostsAcceleration
    fn boosts_acceleration(self) -> bool {
        matches!(self, Self::SparkPlug | Self::Piston)
    }

    /// port: EngineItemTypeEx.BoostsTopSpeed
    fn boosts_top_speed(self) -> bool {
        matches!(self, Self::Carburetor | Self::Crankshaft | Self::Piston)
    }

    /// port: EngineItemTypeEx.BoostsFuelEconomy
    fn boosts_fuel_economy(self) -> bool {
        matches!(self, Self::Carburetor | Self::Valve)
    }
}

/// One item of the container (`itemList` order): its `ItemModEngineItem` (kind, tier), amount
/// and `isBroken`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub engine_item: Option<(PartKind, i32)>,
    pub amount: i32,
    pub broken: bool,
}

/// The container and its prefab's boost slot counts (`accelerationBoostSlots`, `topSpeedBoostSlots`,
/// `fuelEconomyBoostSlots`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Storage {
    pub id: u64,
    pub capacity: i32,
    pub items: Vec<Part>,
    pub boost_slots: [i32; 3],
    pub loadout: EngineParts,
}

/// port: EngineStorage.GetTierValue
fn tier_value(tier: i32) -> f32 {
    match tier {
        1 => 0.6,
        2 => 0.8,
        3 => 1.0,
        _ => 0.0,
    }
}

/// port: EngineStorage.GetContainerItemsValueFor
fn items_value_for(s: &Storage, boosts: fn(PartKind) -> bool) -> f32 {
    let mut sum = 0.0f32;
    for p in &s.items {
        if let Some((kind, tier)) = p.engine_item
            && boosts(kind)
            && !p.broken
        {
            sum = (sum as f64 + p.amount as f64 * tier_value(tier) as f64) as f32;
        }
    }
    sum
}

/// port: EngineStorage.RefreshLoadoutData — `SendNetworkUpdate` is the engine's; then the parent
/// engine module's `RefreshPerformanceStats` (`module`, when the parent is one).
pub fn refresh_loadout_data(env: &mut dyn Env, s: &mut Storage, module: Option<&mut EngineModule>) {
    traced(env, "EngineStorage.RefreshLoadoutData", Some(s.id), &[], |env| {
        let full = s.items.len() as i32 >= s.capacity;
        s.loadout.is_usable = full && s.items.iter().all(|p| !p.broken);
        let [a, t, f] = s.boost_slots.map(|n| n as f32);
        s.loadout.acceleration_boost = items_value_for(s, PartKind::boosts_acceleration) / a;
        s.loadout.top_speed_boost = items_value_for(s, PartKind::boosts_top_speed) / t;
        s.loadout.fuel_economy_boost = items_value_for(s, PartKind::boosts_fuel_economy) / f;
        if let Some(m) = module {
            module_engine::refresh_performance_stats(env, m, Some(s.loadout));
        }
    })
}
