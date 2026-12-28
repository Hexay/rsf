//! Fields ↔ state for the fluid classes (LiquidContainer, WaterCatcher, WaterPump, Sprinkler).

use rsf_vectors::format::f32_val;
use serde_json::{Map, Value};

use super::fields::{b, f, floats, i, list, put};
use crate::kind::Kind;
use crate::liquid::Item;

const AMOUNTS: &str = "inventory.itemList.*.amount";
const SHORTS: &str = "inventory.itemList.*.info.shortname";
const TYPES: &str = "inventory.itemList.*.info.itemType";
/// `ItemType.Liquid`; crude oil is `Generic` (1) though a crude tank holds it.
const LIQUID: i32 = 2;
const GENERIC: i32 = 1;

fn ids(v: &Map<String, Value>, k: &str) -> Vec<u64> {
    list(v, k).iter().filter_map(Value::as_u64).collect()
}

/// A destroyed entity vanilla's set still holds (recorded `null`): an id no node has.
const KILLED: u64 = u64::MAX - 64;

/// Like [`ids`], a `null` (a destroyed target) kept as a [`KILLED`] placeholder.
fn ids_with_killed(v: &Map<String, Value>, k: &str) -> Vec<u64> {
    list(v, k).iter().enumerate().filter_map(|(i, x)| if x.is_null() { Some(KILLED + i as u64) } else { x.as_u64() }).collect()
}

fn id_or_killed(c: u64) -> Value {
    if c >= KILLED { Value::Null } else { Value::from(c) }
}

fn short(v: &Map<String, Value>, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::to_string)
}

fn ref_id(v: Option<u64>) -> Value {
    v.map_or(Value::Null, Value::from)
}

pub fn read(kind: &mut Kind, v: &Map<String, Value>) {
    match kind {
        Kind::Liquid(x) => {
            let amount = list(v, AMOUNTS).first().and_then(Value::as_i64);
            x.item = amount.map(|a| Item { short: list(v, SHORTS).first().and_then(Value::as_str).unwrap_or("water").to_string(), amount: a as i32, removing: false });
            x.max_stack = i(v, "inventory.maxStackSize").or(i(v, "maxStackSize")).unwrap_or(x.max_stack);
            if let Some(c) = x.crude.as_mut() {
                c.max_stack_size = i(v, "maxStackSize").unwrap_or(x.max_stack);
            }
            x.valid_items = list(v, "ValidItems.*.shortname").iter().filter_map(Value::as_str).map(str::to_string).collect();
            x.default_liquid = short(v, "defaultLiquid.shortname");
            x.only_allowed = short(v, "onlyAllowedItem.shortname");
            x.starting_amount = i(v, "startingAmount").unwrap_or(0);
            x.autofill_outputs = b(v, "autofillOutputs").unwrap_or(x.autofill_outputs);
            x.autofill_tick_rate = f(v, "autofillTickRate").unwrap_or(x.autofill_tick_rate);
            x.autofill_tick_amount = i(v, "autofillTickAmount").unwrap_or(x.autofill_tick_amount);
            x.max_output_flow = i(v, "maxOutputFlow").unwrap_or(x.max_output_flow);
            x.current_drain_amount = i(v, "currentDrainAmount").unwrap_or(0);
            x.connected_list = ids(v, "connectedList");
            x.push_targets = ids_with_killed(v, "pushTargets");
            x.consider_connected_to = v.get("considerConnectedTo").and_then(Value::as_u64);
            x.water_transfer_start_time = f(v, "waterTransferStartTime").unwrap_or(0.0);
            x.last_output_drain_update = f(v, "lastOutputDrainUpdate").unwrap_or(0.0);
            if let Some(p) = x.pump.as_mut() {
                p.pump_interval = f(v, "PumpInterval").unwrap_or(p.pump_interval);
                p.amount_per_pump = i(v, "AmountPerPump").unwrap_or(p.amount_per_pump);
                p.power_consumption = i(v, "PowerConsumption").unwrap_or(p.power_consumption);
            }
            if let Some(w) = x.well.as_mut() {
                w.calories_per_pump = f(v, "caloriesPerPump").unwrap_or(w.calories_per_pump);
                w.pressure_per_pump = f(v, "pressurePerPump").unwrap_or(w.pressure_per_pump);
                w.water_per_pump = i(v, "waterPerPump").unwrap_or(w.water_per_pump);
                w.current_pressure = f(v, "currentPressure").unwrap_or(0.0);
            }
            if let Some(p) = x.purifier.as_mut() {
                p.fresh_water = short(v, "freshWater.shortname").unwrap_or(std::mem::take(&mut p.fresh_water));
                p.water_to_process_per_minute = i(v, "waterToProcessPerMinute").unwrap_or(p.water_to_process_per_minute);
                p.fresh_water_ratio = i(v, "freshWaterRatio").unwrap_or(p.fresh_water_ratio);
                p.stop_when_output_full = b(v, "stopWhenOutputFull").unwrap_or(p.stop_when_output_full);
                p.dirty_water_processed = f(v, "dirtyWaterProcssed").unwrap_or(0.0);
                p.pending_fresh_water = f(v, "pendingFreshWater").unwrap_or(0.0);
                if let Some((t, d)) = p.powered.as_mut() {
                    *t = f(v, "ConvertInterval").unwrap_or(*t);
                    *d = i(v, "PowerDrain").unwrap_or(*d);
                }
            }
            if let Some(c) = x.catcher.as_mut() {
                c.next_collect = f(v, "nextCollect").unwrap_or(0.0);
                c.override_collect_interval = f(v, "overrideCollectInterval").unwrap_or(0.0);
                c.conditional_spawning = b(v, "conditionalSpawning").unwrap_or(false);
                c.do_dripping_flags = b(v, "doDrippingFlags").unwrap_or(false);
                c.required_powergrid_stage = i(v, "requiredPowergridStage").unwrap_or(0);
                c.item_to_create = short(v, "itemToCreate.shortname").or(c.item_to_create.take());
                c.max_item_to_create = f(v, "maxItemToCreate").unwrap_or(c.max_item_to_create);
                c.require_outside = b(v, "requireOutside").unwrap_or(c.require_outside);
                c.rain_test_position = v.get("rainTestPosition").and_then(floats).unwrap_or(c.rain_test_position);
                c.rain_test_size = f(v, "rainTestSize").unwrap_or(c.rain_test_size);
                c.lock_inventory = b(v, "lockInventory").unwrap_or(false);
                c.require_oil_switch_active = b(v, "requireOilSwitchActive").unwrap_or(false);
                c.saved_oil_production_warm_up = f(v, "savedOilProductionWarmUp").unwrap_or(-1.0);
                for (k, key) in ["baseRate", "fogRate", "rainRate", "snowRate"].iter().enumerate() {
                    c.rates[k] = f(v, &format!("collectionRates.{key}")).unwrap_or(0.0);
                }
                c.current_oil_rig_multiplier = f(v, "currentOilRigMultiplier").unwrap_or(0.0);
                c.oil_production_warm_up = f(v, "oilProductionWarmUp").unwrap_or(0.0);
            }
        }
        Kind::Sprinkler(s) => {
            s.splash_frequency = f(v, "SplashFrequency").unwrap_or(s.splash_frequency);
            s.water_per_splash = i(v, "WaterPerSplash").unwrap_or(s.water_per_splash);
            s.decay_per_splash = f(v, "DecayPerSplash").unwrap_or(s.decay_per_splash);
            s.fuel_type = short(v, "currentFuelType.shortname");
            s.fuel_source = v.get("currentFuelSource").and_then(Value::as_u64);
            s.update_splashable_cache = f(v, "updateSplashableCache").unwrap_or(0.0);
            s.time_since_fuel_type_request = f(v, "timeSinceFuelTypeRequest").unwrap_or(0.0);
            s.force_update_splashables = b(v, "forceUpdateSplashables").unwrap_or(false);
            s.eyes = v.get("Eyes.position").and_then(floats).unwrap_or(s.eyes);
            s.up = v.get("transform.up").and_then(floats).unwrap_or(s.up);
        }
        _ => {}
    }
}

pub fn write(kind: &Kind, m: &mut Map<String, Value>) {
    match kind {
        Kind::Liquid(x) => {
            let items: Vec<&Item> = x.item.iter().collect();
            put(m, AMOUNTS, Value::Array(items.iter().map(|i| Value::from(i.amount)).collect()));
            put(m, SHORTS, Value::Array(items.iter().map(|i| Value::from(i.short.clone())).collect()));
            put(m, TYPES, Value::Array(items.iter().map(|i| Value::from(if i.short == crate::crude::CRUDE { GENERIC } else { LIQUID })).collect()));
            put(m, "currentDrainAmount", x.current_drain_amount);
            put(m, "connectedList", Value::Array(x.connected_list.iter().map(|&c| Value::from(c)).collect()));
            put(m, "pushTargets", Value::Array(x.push_targets.iter().map(|&c| id_or_killed(c)).collect()));
            put(m, "pushTargets.Count", x.push_targets.len() as i64);
            put(m, "waterTransferStartTime", f32_val(x.water_transfer_start_time));
            put(m, "lastOutputDrainUpdate", f32_val(x.last_output_drain_update));
            if let Some(c) = &x.catcher {
                put(m, "nextCollect", f32_val(c.next_collect));
                put(m, "currentOilRigMultiplier", f32_val(c.current_oil_rig_multiplier));
                put(m, "oilProductionWarmUp", f32_val(c.oil_production_warm_up));
                put(m, "savedOilProductionWarmUp", f32_val(c.saved_oil_production_warm_up));
            }
            if x.crude.is_some() {
                put(m, "inventory.maxStackSize", x.max_stack);
            }
        }
        Kind::Sprinkler(s) => {
            put(m, "currentFuelType.shortname", s.fuel_type.clone().map_or(Value::Null, Value::from));
            put(m, "currentFuelSource", ref_id(s.fuel_source));
            put(m, "updateSplashableCache", f32_val(s.update_splashable_cache));
            put(m, "timeSinceFuelTypeRequest", f32_val(s.time_since_fuel_type_request));
            put(m, "forceUpdateSplashables", s.force_update_splashables);
        }
        _ => {}
    }
}
