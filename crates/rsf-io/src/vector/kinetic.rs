//! Fields ↔ state for the kinetic classes (ProgressDoor, SlidingProgressDoor, WheelSwitch,
//! WaterTreatmentWaterTank).

use rsf_vectors::format::f32_val;
use serde_json::{Map, Value};

use super::fields::{f, i, put};
use crate::gearbox::GearBox;
use crate::kind::Kind;

/// A `Vector3` as the probe writes it (three float bit strings) or as truth does (`{x,y,z}`).
fn v3(v: &Map<String, Value>, k: &str) -> Option<[f32; 3]> {
    if let Some(o) = v.get(k).and_then(Value::as_object) {
        let c = |a: &str| o.get(a).and_then(Value::as_f64).map(|x| x as f32);
        return Some([c("x")?, c("y")?, c("z")?]);
    }
    super::queued::vec3(v, k)
}

pub fn read(kind: &mut Kind, v: &Map<String, Value>) {
    match kind {
        Kind::ProgressDoor(d) => {
            d.stored_energy = f(v, "storedEnergy").unwrap_or(0.0);
            d.energy_for_open = f(v, "energyForOpen").unwrap_or(d.energy_for_open);
            d.seconds_to_close = f(v, "secondsToClose").unwrap_or(d.seconds_to_close);
            if let Some(s) = d.sliding.as_mut() {
                s.open_position = v3(v, "openPosition").unwrap_or_default();
                s.closed_position = v3(v, "closedPosition").unwrap_or_default();
                s.door_local = v3(v, "doorObject.transform.localPosition").unwrap_or(s.closed_position);
                s.last_energy_time = f(v, "lastEnergyTime").unwrap_or(0.0);
                s.last_server_update_time = f(v, "lastServerUpdateTime").unwrap_or(0.0);
                s.phys_box = v.get("vehiclePhysBox.ContentsCount").and_then(Value::as_i64).map(|n| n as i32);
            }
        }
        Kind::WheelSwitch(w) => {
            w.rotate_progress = f(v, "rotateProgress").unwrap_or(0.0);
            w.kinetic_energy_per_sec = f(v, "kineticEnergyPerSec").unwrap_or(w.kinetic_energy_per_sec);
            w.rotator = v.get("rotatorPlayer").and_then(Value::as_u64);
        }
        Kind::Tank(x) => {
            x.pressure = f(v, "__sync_Pressure").unwrap_or(0.0);
            x.flow_rate_per_minute = f(v, "FlowRatePerMinute").unwrap_or(0.0);
            // TimeSince's one field: the stamp
            x.last_increase = f(v, "timeSinceLastPressureIncrease").unwrap_or(0.0);
            x.latest_flow_rate = i(v, "latestFlowRate").unwrap_or(0);
        }
        _ => {}
    }
}

/// ItemRestrictedWheelSwitch (prefab fields, or the probe's).
pub fn gear_read(g: &mut GearBox, v: &Map<String, Value>) {
    g.rotate_speed = f(v, "rotateSpeed").unwrap_or(g.rotate_speed);
    g.power_output = f(v, "powerOutput").unwrap_or(g.power_output);
    g.max_power_output_threshold = f(v, "maxPowerOutputThreshold").unwrap_or(g.max_power_output_threshold);
    g.max_power_decay_per_sec = f(v, "maxPowerDecayPerSecond").unwrap_or(g.max_power_decay_per_sec);
    g.destroy_every = i(v, "destroyPassthroughItemEveryXSeconds").unwrap_or(0);
    g.last_destroyed_item_timer = i(v, "lastDestroyedItemTimer").unwrap_or(0);
    g.rotate_progress = f(v, "__sync_rotateProgress").unwrap_or(0.0);
    g.outputted_power = f(v, "__sync_outputtedPower").unwrap_or(0.0);
    g.rotator = v.get("rotatorPlayer").and_then(Value::as_u64);
    g.passthrough_item_id = i(v, "__sync_PassthroughItemId").unwrap_or(0);
}

pub fn gear_write(g: &GearBox, m: &mut Map<String, Value>) {
    put(m, "rotatorPlayer", g.rotator.map_or(Value::Null, Value::from));
    put(m, "__sync_PassthroughItemId", g.passthrough_item_id);
    put(m, "lastDestroyedItemTimer", g.last_destroyed_item_timer);
    put(m, "__sync_rotateProgress", f32_val(g.rotate_progress));
    put(m, "__sync_outputtedPower", f32_val(g.outputted_power));
}

pub fn write(kind: &Kind, m: &mut Map<String, Value>) {
    match kind {
        Kind::ProgressDoor(d) => {
            put(m, "storedEnergy", f32_val(d.stored_energy));
            if let Some(s) = &d.sliding {
                put(m, "lastEnergyTime", f32_val(s.last_energy_time));
                put(m, "lastServerUpdateTime", f32_val(s.last_server_update_time));
                put(m, "doorObject.transform.localPosition", crate::trace::vec3(s.door_local));
            }
        }
        Kind::WheelSwitch(w) => put(m, "rotateProgress", f32_val(w.rotate_progress)),
        Kind::Tank(x) => {
            put(m, "__sync_Pressure", f32_val(x.pressure));
            put(m, "FlowRatePerMinute", f32_val(x.flow_rate_per_minute));
            put(m, "timeSinceLastPressureIncrease", f32_val(x.last_increase));
            put(m, "latestFlowRate", x.latest_flow_rate);
        }
        _ => {}
    }
}
