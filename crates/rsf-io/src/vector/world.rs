//! `World` ↔ the probes' statics (keys as data/vector-probes/electricity.toml names them).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use crate::graph::World;
use rsf_vectors::format::f32_of;

pub const OIL: &str = "OilSwitchBroadcast.activeSwitches";
pub const OIL_RECEIVERS: &str = "OilSwitchBroadcast.receivers";
pub const FLOW_RATE: &str = "WaterTreatmentFlowRateBroadcast.WaterTreatmentBroadcastFlowRate";
pub const RECEIVERS: &str = "WaterTreatmentFlowRateBroadcast.receivers";
pub const FORCED_FLOW_RATE: &str = "WaterTreatmentFlowRateBroadcast.forcedFlowRate";
/// The broadcaster components by their tanks' net ids, in list order (`treatment_tanks`).
pub const BROADCASTERS: &str = "WaterTreatmentFlowRateBroadcast.broadcasters.*.Tank";
pub const RF_BROADCASTERS: &str = "RFManager._broadcasters";
pub const RF_LISTENERS: &str = "RFManager._listeners";
pub const RF_BROADCASTING: &str = "RFManager._isFrequencyBroadcasting";

fn ids(v: &Value) -> Vec<u64> {
    v.as_array().into_iter().flatten().filter_map(Value::as_u64).collect()
}

fn sets(v: Option<&Value>) -> BTreeMap<i32, BTreeSet<u64>> {
    let mut m = BTreeMap::new();
    for (k, members) in v.and_then(Value::as_object).into_iter().flatten() {
        if let Ok(f) = k.parse() {
            m.insert(f, ids(members).into_iter().collect());
        }
    }
    m
}

fn sets_val(m: &BTreeMap<i32, BTreeSet<u64>>) -> Value {
    Value::Object(m.iter().map(|(k, s)| (k.to_string(), Value::Array(s.iter().map(|&x| Value::from(x)).collect()))).collect())
}

/// `PowergridManager.Server_GetCurrentPowerlineEnergy` from its inputs.
fn powerline_energy(s: &Map<String, Value>) -> i32 {
    let int = |k: &str| s.get(k).and_then(Value::as_i64).unwrap_or(0) as i32;
    if s.get("PowergridManager.ServerInstance.isSpawned").is_none_or(Value::is_null) {
        return 0;
    }
    let fuses = (int("PowergridManager.insertedFuses.Count") + int("Powergrid.simulatePowerPlantFuses")).max(0);
    if fuses <= 0 {
        return 0;
    }
    let sockets = int("PowergridManager.fuseSocketsCount");
    let t = if sockets > 1 { ((fuses - 1) as f32 / (sockets - 1) as f32).clamp(0.0, 1.0) } else { 0.0 };
    let (a, b) = (int("Powergrid.powerlineBasePowerOutput") as f32, int("Powergrid.powerlineMaxPowerOutput") as f32);
    // Mathf.Lerp
    rsf_unity::cast::f32_i32(a + (b - a) * t)
}

pub fn read(s: &Map<String, Value>) -> World {
    World {
        oil_active: s.get(OIL).map(ids).unwrap_or_default(),
        oil_receivers: s.get(OIL_RECEIVERS).map(ids).unwrap_or_default(),
        rf_broadcasters: sets(s.get(RF_BROADCASTERS)),
        rf_listeners: sets(s.get(RF_LISTENERS)),
        rf_broadcasting: s
            .get(RF_BROADCASTING)
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.parse().ok()?, v.as_bool()?)))
            .collect(),
        powerline_energy: powerline_energy(s),
        oil_production_start_delay: s.get("WaterCatcher.OilProductionStartDelay").and_then(f32_of).unwrap_or(900.0),
        turret_power_counter: s.get("AutoTurret.GlobalPowerCounter").and_then(Value::as_i64).unwrap_or(0) as i32,
        stations_on: Default::default(),
        force_enable_conditional_spawning: s.get("WaterCatcher.ForceEnableConditionalSpawning").and_then(Value::as_bool).unwrap_or(false),
        treatment_flow_rate: s.get(FLOW_RATE).and_then(f32_of).unwrap_or(0.0),
        treatment_receivers: s.get(RECEIVERS).and_then(Value::as_i64).unwrap_or(0) as i32,
        evaporation_per_minute: s.get("WaterTreatmentWaterCatcher.evaporationPerMinute").and_then(f32_of).unwrap_or(200.0),
        treatment_tanks: s.get(BROADCASTERS).map(ids).unwrap_or_default(),
        treatment_forced_flow_rate: s.get(FORCED_FLOW_RATE).and_then(f32_of).unwrap_or(-1.0),
        tank_maximum_pressure: s.get("WaterTreatmentWaterTank.maximumPressure").and_then(f32_of).unwrap_or(360.0),
        tank_max_flow_rate_per_minute: s.get("WaterTreatmentWaterTank.maxFlowRatePerMinute").and_then(f32_of).unwrap_or(1020.0),
        tank_pressure_decay_per_minute: s.get("WaterTreatmentWaterTank.pressureDecayPerMinute").and_then(f32_of).unwrap_or(1.0),
    }
}

pub fn write(w: &World, out: &mut Map<String, Value>) {
    out.insert(OIL.into(), Value::Array(w.oil_active.iter().map(|&x| Value::from(x)).collect()));
    out.insert(OIL_RECEIVERS.into(), Value::Array(w.oil_receivers.iter().map(|&x| Value::from(x)).collect()));
    out.insert(FLOW_RATE.into(), rsf_vectors::format::f32_val(w.treatment_flow_rate));
    out.insert(RECEIVERS.into(), Value::from(w.treatment_receivers));
    out.insert(BROADCASTERS.into(), Value::Array(w.treatment_tanks.iter().map(|&x| Value::from(x)).collect()));
    out.insert(RF_BROADCASTERS.into(), sets_val(&w.rf_broadcasters));
    out.insert(RF_LISTENERS.into(), sets_val(&w.rf_listeners));
    out.insert(RF_BROADCASTING.into(), Value::Object(w.rf_broadcasting.iter().map(|(k, v)| (k.to_string(), Value::from(*v))).collect()));
    out.insert("AutoTurret.GlobalPowerCounter".into(), Value::from(w.turret_power_counter));
}

/// Vanilla's HashSet-valued statics with their members sorted (what `write` reports).
pub fn normalize(key: &str, v: &Value) -> Value {
    if key == RF_BROADCASTERS || key == RF_LISTENERS {
        sets_val(&sets(Some(v)))
    } else {
        v.clone()
    }
}
