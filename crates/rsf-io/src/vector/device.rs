//! `Kind::Device` fields ↔ the probe's (`crate::device`).

use serde_json::{Map, Value};

use super::fields::{b, f, i, list, put};
use crate::device::Device;
use rsf_vectors::format::f32_val;

/// `SmartAlarm.Value`'s backing field.
const VALUE: &str = "<Value>k__BackingField";

/// Overwrites `d`'s class defaults with the prefab/probe fields in `v`.
pub fn read(d: &mut Device, v: &Map<String, Value>) {
    match d {
        Device::FuelGenerator(x) => {
            x.output_energy = i(v, "outputEnergy").unwrap_or(x.output_energy);
            x.fuel_per_sec = f(v, "fuelPerSec").unwrap_or(x.fuel_per_sec);
            x.pending_fuel = f(v, "pendingFuel").unwrap_or(x.pending_fuel);
            x.fuel_tick_rate = f(v, "fuelTickRate").unwrap_or(x.fuel_tick_rate);
            x.fuel = slot0_amount(v).unwrap_or(0);
        }
        Device::Seismic(x) => {
            x.range = i(v, "range").unwrap_or(x.range);
            x.vibration_level = i(v, "vibrationLevel").unwrap_or(x.vibration_level);
        }
        Device::Reactive(x) => {
            x.activation_power_time = f(v, "activationPowerTime").unwrap_or(x.activation_power_time);
            x.activation_power_amount = i(v, "activationPowerAmount").unwrap_or(x.activation_power_amount);
            x.knockdown_health = f(v, "knockdownHealth").unwrap_or(x.knockdown_health);
            x.last_toggle_time = f(v, "lastToggleTime").unwrap_or(x.last_toggle_time);
            x.input_reset = i(v, "inputAmountReset").unwrap_or(x.input_reset);
            x.input_lower = i(v, "inputAmountLower").unwrap_or(x.input_lower);
        }
        Device::FurnaceIo { consumption, .. } => *consumption = i(v, "PowerConsumption").unwrap_or(*consumption),
        Device::SamSite(x) => {
            x.static_respawn = b(v, "staticRespawn").unwrap_or(x.static_respawn);
            x.input1_amount = i(v, "input1Amount").unwrap_or(x.input1_amount);
            x.low_ammo_threshold = i(v, "lowAmmoThreshold").unwrap_or(x.low_ammo_threshold);
            x.ammo = i(v, "ammoItem.amount");
            x.has_target = v.get("currentTarget").is_some_and(|t| !t.is_null());
        }
        Device::CableTunnel(a) => {
            // a fresh prefab has none (all 0)
            for (k, x) in list(v, "inputAmounts.*").iter().filter_map(Value::as_i64).take(4).enumerate() {
                a[k] = x as i32;
            }
        }
        Device::CommandBlock { current_power } => *current_power = i(v, "currentPower").unwrap_or(*current_power),
        Device::BoomBox { power_usage } => *power_usage = i(v, "PowerUsageWhilePlaying").unwrap_or(*power_usage),
        Device::CarGarage { needs_electricity } => *needs_electricity = b(v, "needsElectricity").unwrap_or(*needs_electricity),
        Device::SmartAlarm { value } => *value = b(v, VALUE).unwrap_or(*value),
        // Telephone.CallState: Ringing 2, InProcess 3
        Device::Telephone { in_call } => *in_call = matches!(i(v, "Controller.serverState"), Some(2 | 3)),
    }
}

/// The amount of the item in inventory slot 0 (`GetSlot(0)`).
fn slot0_amount(v: &Map<String, Value>) -> Option<i32> {
    let at = list(v, "inventory.itemList.*.position").iter().position(|p| p.as_i64() == Some(0))?;
    list(v, "inventory.itemList.*.amount").get(at)?.as_i64().map(|a| a as i32)
}

/// The modelled class fields, as the probe writes them.
pub fn write(d: &Device, m: &mut Map<String, Value>) {
    match d {
        Device::FuelGenerator(x) => put(m, "pendingFuel", f32_val(x.pending_fuel)),
        Device::Seismic(x) => {
            put(m, "range", x.range);
            put(m, "vibrationLevel", x.vibration_level);
        }
        Device::Reactive(x) => {
            put(m, "knockdownHealth", f32_val(x.knockdown_health));
            put(m, "lastToggleTime", f32_val(x.last_toggle_time));
            put(m, "inputAmountReset", x.input_reset);
            put(m, "inputAmountLower", x.input_lower);
        }
        Device::SamSite(x) => put(m, "input1Amount", x.input1_amount),
        Device::CableTunnel(a) => put(m, "inputAmounts.*", Value::Array(a.iter().map(|&x| Value::from(x)).collect())),
        Device::CommandBlock { current_power } => put(m, "currentPower", *current_power),
        Device::SmartAlarm { value } => put(m, VALUE, *value),
        Device::FurnaceIo { .. } | Device::BoomBox { .. } | Device::Telephone { .. } | Device::CarGarage { .. } => {}
    }
}
