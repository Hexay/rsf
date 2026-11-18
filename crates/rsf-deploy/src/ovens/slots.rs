//! The oven's item rules and the virtual getters: temperature, smelting speed, fuel, slot ranges,
//! `ItemFilter`, `GetIdealSlot`.

use serde_json::Value;

use super::{Kind, Oven, OvenEnv, OvenItem, flags, traced};
use crate::env::traced_on;

pub(crate) fn item_args(i: &OvenItem) -> [(&'static str, Value); 2] {
    [("item.info.itemid", Value::from(i.itemid)), ("item.amount", Value::from(i.amount))]
}

/// port: BaseOven.cookingTemperature
pub fn cooking_temperature(env: &mut dyn OvenEnv, o: &Oven) -> f32 {
    traced(env, "BaseOven.get_cookingTemperature", o, &[], |_| temperature_of(o.def.temperature))
}

/// `TemperatureType` → degrees.
pub fn temperature_of(t: i32) -> f32 {
    match t {
        4 => 1500.0,
        2 => 200.0,
        3 => 1000.0,
        1 => 50.0,
        5 => 30.0,
        _ => 15.0,
    }
}

/// port: BaseOven.GetSmeltingSpeed
pub fn smelting_speed(env: &mut dyn OvenEnv, o: &Oven) -> f32 {
    traced(env, "BaseOven.GetSmeltingSpeed", o, &[], |_| o.def.smelt_speed as f32)
}

/// port: BaseOven.GetTemperature — 15° unless on.
pub fn get_temperature(env: &mut dyn OvenEnv, o: &Oven, slot: i32) -> f32 {
    traced(env, "BaseOven.GetTemperature", o, &[("slot", Value::from(slot))], |env| {
        if !o.has(flags::ON) { 15.0 } else { cooking_temperature(env, o) }
    })
}

/// port: BaseOven.IsAlwaysOn
pub fn is_always_on(env: &mut dyn OvenEnv, o: &Oven) -> bool {
    traced(env, "BaseOven.IsAlwaysOn", o, &[], |env| o.has(flags::RESERVED9) && env.always_on_enabled())
}

/// `can_run_with_no_fuel_unrouted`, BaseOven's own through `OvenEnv::route_can_run_with_no_fuel`.
pub fn can_run_with_no_fuel(env: &mut dyn OvenEnv, o: &Oven) -> bool {
    let native = can_run_with_no_fuel_unrouted(env, o);
    if o.def.kind == Kind::Base { env.route_can_run_with_no_fuel(o, native) } else { native }
}

/// port: BaseOven.CanRunWithNoFuel (+ Stove's, Composter's: true; ElectricOven's: its IO powered)
pub fn can_run_with_no_fuel_unrouted(env: &mut dyn OvenEnv, o: &Oven) -> bool {
    let f = format!("{}.get_CanRunWithNoFuel", o.def.kind.class());
    traced(env, &f, o, &[], |env| match o.def.kind {
        Kind::Base => is_always_on(env, o),
        Kind::Stove | Kind::Composter => true,
        Kind::Electric => {
            o.spawned_io != 0
                && traced_on(env, "IOEntity.IsPowered", Some(o.spawned_io), &[], |env| env.is_powered(o.spawned_io))
        }
    })
}

/// port: BaseOven.AutomaticallyStartCooking (+ Stove's, Composter's: true)
pub fn automatically_start_cooking(env: &mut dyn OvenEnv, o: &Oven) -> bool {
    let (f, on) = match o.def.kind {
        Kind::Stove => ("Stove.get_AutomaticallyStartCooking", true),
        Kind::Composter => ("Composter.get_AutomaticallyStartCooking", true),
        _ => ("BaseOven.get_AutomaticallyStartCooking", false),
    };
    traced(env, f, o, &[], |_| on)
}

/// port: BaseOven.IsBurnableItem — burnable, of the oven's fuel type if it has one.
pub fn is_burnable_item(env: &mut dyn OvenEnv, o: &Oven, item: &OvenItem) -> bool {
    traced(env, "BaseOven.IsBurnableItem", o, &item_args(item), |env| {
        env.item_info(item.itemid).is_some_and(|d| d.burnable.is_some()) && o.def.fuel_type.is_none_or(|t| t == item.itemid)
    })
}

/// port: BaseOven.IsBurnableByproduct
fn is_burnable_byproduct(env: &mut dyn OvenEnv, o: &Oven, item: &OvenItem) -> bool {
    let by = o.def.fuel_type.and_then(|t| env.item_info(t)).and_then(|d| d.burnable).and_then(|b| b.byproduct_item);
    by == Some(item.itemid)
}

/// port: BaseOven.IsMaterialInput — cookable (compostable in a composter) within `[lowTemp, highTemp]`.
pub fn is_material_input(env: &mut dyn OvenEnv, o: &Oven, item: &OvenItem) -> bool {
    traced(env, "BaseOven.IsMaterialInput", o, &item_args(item), |env| {
        let info = env.item_info(item.itemid);
        let c = if o.def.kind == Kind::Composter { info.and_then(|d| d.compostable) } else { info.and_then(|d| d.cookable) };
        let Some(c) = c else { return false };
        // the property is read once per comparison
        !(c.low_temp as f32 > cooking_temperature(env, o) || (c.high_temp as f32) < cooking_temperature(env, o))
    })
}

/// port: BaseOven.IsOutputItem — a material output at the oven's temperature, or the fuel's byproduct.
pub fn is_output_item(env: &mut dyn OvenEnv, o: &Oven, item: &OvenItem) -> bool {
    traced(env, "BaseOven.IsOutputItem", o, &item_args(item), |env| {
        let t = cooking_temperature(env, o);
        env.is_material_output(t, item.itemid) || is_burnable_byproduct(env, o, item)
    })
}

/// port: BaseOven.GetAllowedSlots — `(min, max)` inclusive.
fn allowed_slots(env: &mut dyn OvenEnv, o: &Oven, item: &OvenItem) -> Option<(i32, i32)> {
    let d = &o.def;
    if is_burnable_item(env, o, item) {
        return Some((0, d.fuel_slots - 1));
    }
    if is_output_item(env, o, item) {
        return Some((d.output_index(), d.output_index() + d.output_slots - 1));
    }
    is_material_input(env, o, item).then(|| (d.input_index(), d.input_index() + d.input_slots - 1))
}

/// port: BaseOven.ItemFilter — never slot -1; outputs refused from players; within the item's
/// allowed slots (StorageContainer's own filter passes every oven item).
pub fn item_filter(env: &mut dyn OvenEnv, o: &Oven, player: Option<u64>, item: &OvenItem, slot: i32) -> bool {
    let args = [("targetSlot", Value::from(slot)), ("player", player.map_or(Value::Null, Value::from))];
    let args: Vec<_> = args.into_iter().chain(item_args(item)).collect();
    traced(env, "BaseOven.ItemFilter", o, &args, |env| {
        if slot == -1 || (is_output_item(env, o, item) && player.is_some()) {
            return false;
        }
        allowed_slots(env, o, item).is_some_and(|(lo, hi)| slot >= lo && slot <= hi)
    })
}

/// port: Item.CanStack (what an oven's items differ in: id, uid, skin, full condition).
pub fn can_stack(env: &mut dyn OvenEnv, a: &OvenItem, b: &OvenItem) -> bool {
    let stack = |env: &mut dyn OvenEnv, i: &OvenItem| env.item_info(i.itemid).map_or(1, |d| d.stackable);
    a.uid != b.uid
        && stack(env, a) > 1
        && stack(env, b) > 1
        && a.itemid == b.itemid
        && a.skin == b.skin
        && !a.damaged
        && !b.damaged
}

pub(crate) fn max_stack(env: &mut dyn OvenEnv, i: &OvenItem) -> i32 {
    env.item_info(i.itemid).map_or(1, |d| d.stackable)
}

/// port: BaseOven.GetIdealSlot — the first empty or stackable slot of the allowed range; -1.
pub fn get_ideal_slot(env: &mut dyn OvenEnv, o: &Oven, player: Option<u64>, item: &OvenItem) -> i32 {
    let args: Vec<_> = [("player", player.map_or(Value::Null, Value::from))].into_iter().chain(item_args(item)).collect();
    traced(env, "BaseOven.GetIdealSlot", o, &args, |env| {
        let Some((lo, hi)) = allowed_slots(env, o, item) else { return -1 };
        for i in lo..=hi {
            let Some(s) = o.slot(i) else { return i };
            let s = &o.items[s];
            if can_stack(env, s, item) && s.amount < max_stack(env, s) {
                return i;
            }
        }
        -1
    })
}

/// port: BaseOven.HasInputItems — any item (removed ones included) in the input range.
pub fn has_input_items(env: &mut dyn OvenEnv, o: &Oven) -> bool {
    traced(env, "BaseOven.HasInputItems", o, &[], |_| {
        let (lo, hi) = (o.def.input_index(), o.def.output_index());
        o.items.iter().any(|i| i.position >= lo && i.position < hi)
    })
}

/// port: BaseOven.FindBurnable — the first burnable in `itemList` order (its uid). A plugin's
/// item outside the oven is none here.
pub fn find_burnable(env: &mut dyn OvenEnv, o: &Oven) -> Option<u64> {
    if let Some(uid) = env.on_find_burnable(o) {
        return o.items.iter().any(|i| i.uid == uid).then_some(uid);
    }
    for i in &o.items {
        if is_burnable_item(env, o, i) {
            return Some(i.uid);
        }
    }
    None
}
