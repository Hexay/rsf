//! Fields ↔ state for the work-queue classes (SolarPanel, ElectricWaterWheel, WaterCatcher) and
//! the stateful logic (ElectricalDFlipFlop, PowerCounter, RANDSwitch).

use rsf_vectors::format::f32_val;
use serde_json::{Map, Value};

use super::fields::{b, f, i, list, put};
use crate::kind::Kind;

/// Reads `kind`'s fields; false for a class not handled here.
pub fn read(kind: &mut Kind, v: &Map<String, Value>) -> bool {
    match kind {
        Kind::Solar(s) => {
            s.maximal_power_output = i(v, "maximalPowerOutput").unwrap_or(s.maximal_power_output);
            s.dot_minimum = f(v, "dot_minimum").unwrap_or(s.dot_minimum);
            s.dot_maximum = f(v, "dot_maximum").unwrap_or(s.dot_maximum);
            s.last_sun_update = f(v, "lastSunUpdate").unwrap_or(0.0);
            // transforms and health: a vector's watch paths; the server's host sets them
            s.sampler_forward = vec3(v, "sunSampler.forward").unwrap_or(s.sampler_forward);
            s.sampler_position = vec3(v, "sunSampler.position").unwrap_or(s.sampler_position);
            s.health_fraction = f(v, "healthFraction").unwrap_or(s.health_fraction);
        }
        Kind::Wheel(w) => {
            w.max_power_generation_from_water = i(v, "maxPowerGenerationFromWater").unwrap_or(w.max_power_generation_from_water);
            w.max_power_generation_from_manual_use = i(v, "maxPowerGenerationFromManualUse").unwrap_or(w.max_power_generation_from_manual_use);
            w.manual_power_lerp_speed = f(v, "manualPowerLerpSpeed").unwrap_or(w.manual_power_lerp_speed);
            w.fetched_water_info = b(v, "fetchedWaterInfo").unwrap_or(false);
            w.is_in_water = b(v, "isInWater").unwrap_or(false);
            w.server_water_speed = f(v, "serverWaterSpeed").unwrap_or(0.0);
            w.water_flow_direction = vec3(v, "waterFlowDirection").unwrap_or_default();
            w.topology = i(v, "topology").unwrap_or(0);
            w.water_alignment = b(v, "_waterAlignmentCached").unwrap_or(false).then(|| f(v, "_waterAlignment").unwrap_or(0.0));
            w.time_since_water_update = f(v, "timeSinceWaterUpdate").unwrap_or(0.0);
            w.time_since_power_update = f(v, "timeSincePowerUpdate").unwrap_or(0.0);
            w.is_in_open_water = b(v, "isInOpenWater").unwrap_or(true);
            w.anchor_forward = vec3(v, "alignWithWaterDirectionAnchor.forward").unwrap_or(w.anchor_forward);
            w.sample_position = vec3(v, "waterSamplePoint.position").unwrap_or(w.sample_position);
            w.mountable = v.get("waterWheelMountable.flags").and_then(Value::as_i64).map(|fl| {
                let mounted = v.get("waterWheelMountable._mounted").is_some_and(|m| !m.is_null());
                (mounted, fl & 0x8_0000 != 0)
            });
        }
        Kind::FlipFlop(x) => {
            x.set_amount = i(v, "setAmount").unwrap_or(0);
            x.reset_amount = i(v, "resetAmount").unwrap_or(0);
            x.toggle_amount = i(v, "toggleAmount").unwrap_or(0);
        }
        Kind::Counter(c) => {
            c.counter_number = i(v, "counterNumber").unwrap_or(0);
            c.target_counter_number = i(v, "targetCounterNumber").unwrap_or(c.target_counter_number);
            c.reset_target_number = i(v, "resetTargetNumber").unwrap_or(0);
        }
        Kind::Rand(r) => {
            r.input1_amount = i(v, "input1Amount").unwrap_or(0);
            r.input2_amount = i(v, "input2Amount").unwrap_or(0);
            r.rand = b(v, "rand").unwrap_or(false);
        }
        Kind::Windmill(w) => {
            w.max_power_generation = i(v, "maxPowerGeneration").unwrap_or(w.max_power_generation);
            w.cached_height = f(v, "cachedHeight").unwrap_or(0.0);
            w.server_wind_speed = f(v, "serverWindSpeed").unwrap_or(0.0);
            w.position = vec3(v, "transform.position").unwrap_or(w.position);
            w.up = vec3(v, "transform.up").unwrap_or(w.up);
        }
        Kind::Hbhf(h) => {
            h.range = i(v, "range").unwrap_or(h.range);
            h.detected_players = i(v, "detectedPlayers").unwrap_or(0);
        }
        Kind::CeilingLight { consumption, affects_growables } => {
            *consumption = i(v, "consumptionAmount").unwrap_or(*consumption);
            *affects_growables = b(v, "shouldAffectGrowables").unwrap_or(*affects_growables);
        }
        _ => return false,
    }
    true
}

/// Writes `kind`'s modelled fields; false for a class not handled here.
pub fn write(kind: &Kind, m: &mut Map<String, Value>) -> bool {
    match kind {
        Kind::Solar(s) => put(m, "lastSunUpdate", f32_val(s.last_sun_update)),
        Kind::Wheel(w) => {
            put(m, "fetchedWaterInfo", w.fetched_water_info);
            put(m, "serverWaterSpeed", f32_val(w.server_water_speed));
            put(m, "_waterAlignmentCached", w.water_alignment.is_some());
            put(m, "_waterAlignment", f32_val(w.water_alignment.unwrap_or(0.0)));
            put(m, "timeSinceWaterUpdate", f32_val(w.time_since_water_update));
            put(m, "timeSincePowerUpdate", f32_val(w.time_since_power_update));
            put(m, "isInOpenWater", w.is_in_open_water);
            put(m, "waterFlowDirection", crate::trace::vec3(w.water_flow_direction));
        }
        Kind::FlipFlop(x) => {
            put(m, "setAmount", x.set_amount);
            put(m, "resetAmount", x.reset_amount);
            put(m, "toggleAmount", x.toggle_amount);
        }
        Kind::Counter(c) => {
            put(m, "counterNumber", c.counter_number);
            put(m, "targetCounterNumber", c.target_counter_number);
            put(m, "resetTargetNumber", c.reset_target_number);
        }
        Kind::Rand(r) => {
            put(m, "input1Amount", r.input1_amount);
            put(m, "input2Amount", r.input2_amount);
            put(m, "rand", r.rand);
        }
        Kind::Windmill(w) => {
            put(m, "cachedHeight", f32_val(w.cached_height));
            put(m, "serverWindSpeed", f32_val(w.server_wind_speed));
        }
        Kind::Hbhf(h) => {
            put(m, "range", h.range);
            put(m, "detectedPlayers", h.detected_players);
        }
        Kind::CeilingLight { .. } => {}
        _ => return false,
    }
    true
}

/// A WaterCatcher node's fields (`Io::catchers`).
pub fn catcher_read(v: &Map<String, Value>) -> crate::catcher::Catcher {
    crate::catcher::Catcher {
        flags: i(v, "flags").unwrap_or(0),
        next_collect: f(v, "nextCollect").unwrap_or(0.0),
        override_collect_interval: f(v, "overrideCollectInterval").unwrap_or(0.0),
        conditional_spawning: b(v, "conditionalSpawning").unwrap_or(false),
        do_dripping_flags: b(v, "doDrippingFlags").unwrap_or(false),
        required_powergrid_stage: i(v, "requiredPowergridStage").unwrap_or(0),
        has_resource: list(v, "inventory.itemList.*.amount").first().and_then(Value::as_i64).is_some_and(|a| a > 0),
        push_targets: i(v, "pushTargets.Count").unwrap_or(0),
    }
}

pub fn catcher_write(c: &crate::catcher::Catcher) -> Map<String, Value> {
    let mut m = Map::new();
    put(&mut m, "flags", c.flags);
    put(&mut m, "nextCollect", f32_val(c.next_collect));
    m
}

/// A `Vector3` the probe wrote as three float bit strings.
pub fn vec3(v: &Map<String, Value>, k: &str) -> Option<[f32; 3]> {
    let a = v.get(k)?.as_array()?;
    let x: Vec<f32> = a.iter().filter_map(rsf_vectors::format::f32_of).collect();
    <[f32; 3]>::try_from(x).ok()
}
