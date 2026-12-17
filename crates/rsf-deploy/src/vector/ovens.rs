//! Ovens vectors: the oven node of `pre` built (fields, container, visual food), the port run, its
//! modelled fields written back. Item arguments are found by `item.uid` in the container, else
//! built from the watched fields (a new or removed item).

use std::collections::HashSet;

use rsf_vectors::check::Observed;
use rsf_vectors::format::{f32_of, f32_val};
use rsf_vectors::{Node, Vector};
use serde_json::{Map, Value};

use super::oracle::UNRECORDED;
use super::ovens_env::OvenOracle;
use crate::env::Ret;
use crate::ovens::{self as ov, CookingItem, Kind, Oven, OvenDef, OvenItem};

const KNOWN: [&str; 32] = [
    "BaseOven+BaseOvenWorkQueue.RunJob", "BaseOven.Cook", "BaseOven.IncreaseCookTime", "BaseOven.ConsumeFuel",
    "BaseOven.StartCooking", "BaseOven.StopCooking", "BaseOven.OvenFull", "ElectricOven.OvenFull", "ElectricOven.PauseCooking",
    "BaseOven.UpdateIsCooking", "BaseOven.UpdateAutoState", "BaseOven.HasInputItems", "BaseOven.OnItemAddedOrRemoved",
    "ElectricOven.OnItemAddedOrRemoved", "BaseOven.CookVisuals", "BaseOven.OnItemAddedOrRemovedVisualFood", "BaseOven.ItemFilter",
    "BaseOven.GetIdealSlot", "BaseOven.IsBurnableItem", "BaseOven.IsMaterialInput", "BaseOven.IsOutputItem",
    "BaseOven.get_cookingTemperature", "BaseOven.GetSmeltingSpeed", "BaseOven.GetTemperature", "BaseOven.get_CanRunWithNoFuel",
    "Composter.get_CanRunWithNoFuel", "Stove.get_CanRunWithNoFuel", "ElectricOven.get_CanRunWithNoFuel",
    "BaseOven.get_AutomaticallyStartCooking", "Composter.get_AutomaticallyStartCooking", "Stove.get_AutomaticallyStartCooking",
    "BaseOven.IsAlwaysOn",
];

macro_rules! none {
    ($e:expr) => {{
        $e;
        None
    }};
}

type Field<T> = (&'static str, fn(&T) -> Value);

/// Fields a new item changes that the port can't predict (vanilla's uid counter).
pub const UNMODELLED: [&str; 1] = ["inventory.itemList.*.uid"];

pub fn run(v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
    if !KNOWN.contains(&v.f.as_str()) {
        return None;
    }
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(v, probed)));
    Some(run.unwrap_or_else(|e| match e.downcast_ref::<String>() {
        Some(m) if m.starts_with(UNRECORDED) => Err(m.clone()),
        _ => std::panic::resume_unwind(e),
    }))
}

fn int(n: &Node, k: &str) -> i32 {
    n.v.get(k).and_then(Value::as_i64).unwrap_or(0) as i32
}

fn flag(n: &Node, k: &str) -> bool {
    n.v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

fn float(n: &Node, k: &str) -> Result<f32, String> {
    n.v.get(k).and_then(f32_of).ok_or_else(|| format!("{k} not recorded"))
}

fn col<'a>(n: &'a Node, k: &str) -> Result<&'a Vec<Value>, String> {
    n.v.get(k).and_then(Value::as_array).ok_or_else(|| format!("{k} not recorded"))
}

fn oven_of(n: &Node) -> Result<Oven, String> {
    let kind = match n.ty.as_str() {
        // overrides only looting, SVSwitch and OnCooked
        "BaseOven" | "ModularCarOven" => Kind::Base,
        "Stove" => Kind::Stove,
        "Composter" => Kind::Composter,
        "ElectricOven" => Kind::Electric,
        t => return Err(format!("{t} not ported")),
    };
    let def = OvenDef {
        kind,
        temperature: int(n, "temperature"),
        fuel_type: n.v.get("fuelType.itemid").and_then(Value::as_i64).map(|x| x as i32),
        smelt_speed: int(n, "smeltSpeed"),
        fuel_slots: int(n, "fuelSlots"),
        input_slots: int(n, "inputSlots"),
        output_slots: int(n, "outputSlots"),
        allow_byproduct_creation: flag(n, "allowByproductCreation"),
        has_open_flame: flag(n, "hasOpenFlame"),
        visual_food: flag(n, "visualFood"),
    };
    let i = |k: &str| col(n, &format!("inventory.itemList.*.{k}"));
    let (uid, id, amount, pos, fl, fuel, ctl) = (i("uid")?, i("info.itemid")?, i("amount")?, i("position")?, i("flags")?, i("fuel")?, i("cookTimeLeft")?);
    let items = (0..id.len())
        .map(|k| {
            let num = |c: &Vec<Value>| c.get(k).and_then(Value::as_i64).unwrap_or(0);
            let fl32 = |c: &Vec<Value>| c.get(k).and_then(f32_of).unwrap_or(0.0);
            OvenItem {
                uid: uid.get(k).and_then(Value::as_u64).unwrap_or(0),
                itemid: num(id) as i32,
                amount: num(amount) as i32,
                position: num(pos) as i32,
                flags: num(fl) as i32,
                fuel: fl32(fuel),
                cook_time_left: fl32(ctl),
                removed: num(pos) == -1 && num(amount) == 0,
                ..Default::default()
            }
        })
        .collect();
    let c = |k: &str| col(n, &format!("cookingItems.*.{k}"));
    let (ci, cs, cp, cid, cb, cn) = (c("itemInstanceID")?, c("slotIndex")?, c("cookingProgress")?, c("itemID")?, c("byproductItemID")?, c("initialStackSize")?);
    let cooking_items = (0..ci.len())
        .map(|k| {
            let num = |c: &Vec<Value>| c.get(k).and_then(Value::as_i64).unwrap_or(0) as i32;
            CookingItem {
                item: ci.get(k).and_then(Value::as_u64).unwrap_or(0),
                slot_index: num(cs),
                progress: cp.get(k).and_then(f32_of).unwrap_or(0.0),
                itemid: num(cid),
                byproduct_itemid: num(cb),
                initial_stack: num(cn),
            }
        })
        .collect();
    Ok(Oven {
        id: n.id.ok_or("node id")?,
        def,
        flags: int(n, "flags"),
        temperature: float(n, "inventory.temperature")?,
        capacity: int(n, "inventory.capacity"),
        items,
        queued: false,
        last_cook: float(n, "lastCookUpdate")?,
        last_cook_visuals: float(n, "lastCookVisualsUpdate")?,
        cooking_items,
        spawned_io: n.v.get("spawnedIo.entityRef.uid").and_then(Value::as_u64).unwrap_or(0),
    })
}

/// The item argument `prefix` (`item`, `fuel`): the container's by uid, else from the watch.
fn item_arg(v: &Vector, o: &Oven, prefix: &str) -> Result<OvenItem, String> {
    let a = |k: &str| v.args.get(&format!("{prefix}.{k}"));
    let uid = a("uid").and_then(Value::as_u64).ok_or_else(|| format!("arg {prefix}.uid"))?;
    if let Some(i) = o.item(uid).filter(|_| uid != 0) {
        return Ok(o.items[i].clone());
    }
    let num = |k: &str| a(k).and_then(Value::as_i64).map(|x| x as i32);
    Ok(OvenItem {
        uid,
        itemid: num("info.itemid").ok_or("arg item.info.itemid")?,
        amount: num("amount").unwrap_or(1),
        position: num("position").unwrap_or(-1),
        ..Default::default()
    })
}

fn arg_i32(v: &Vector, k: &str) -> Result<i32, String> {
    v.args.get(k).and_then(Value::as_i64).map(|x| x as i32).ok_or_else(|| format!("arg {k}"))
}

fn arg_f32(v: &Vector, k: &str) -> Result<f32, String> {
    v.args.get(k).and_then(f32_of).ok_or_else(|| format!("arg {k}"))
}

fn check(v: &Vector, probed: &HashSet<String>) -> Result<Observed, String> {
    // private, non-virtual, and all it reads is `temperature`: any subclass, a prefab (no id) too
    if let ("BaseOven.get_cookingTemperature", None, Some(n)) = (v.f.as_str(), v.ent, v.this()) {
        let o = Oven { def: OvenDef { temperature: int(n, "temperature"), ..Default::default() }, ..Default::default() };
        let mut env = OvenOracle::new(v, probed);
        return Ok(Observed { ret: ov::cooking_temperature(&mut env, &o).ret(), this_node: Some(n.v.clone()), ..Default::default() });
    }
    let id = match v.ent {
        Some(id) => id,
        None => v.args.get("oven").and_then(Value::as_u64).ok_or("no oven")?,
    };
    // BuildMaterialOutputCache's first fill reads every prefab's temperature (no entity)
    if v.calls.iter().any(|c| c.f == "BaseOven.get_cookingTemperature" && c.ent.is_none()) {
        return Err("material output cache build (prefabs)".into());
    }
    let n = v.pre.node(id).ok_or("no oven node")?;
    let mut o = oven_of(n)?;
    o.queued = true;
    let item = item_arg(v, &o, "item");
    let mut env = OvenOracle::new(v, probed);
    let e = &mut env;
    let item = || item.clone();
    let added = || v.args.get("bAdded").and_then(Value::as_bool).ok_or("arg bAdded");
    let player = v.args.get("player").and_then(Value::as_u64);
    let ret = match v.f.as_str() {
        "BaseOven+BaseOvenWorkQueue.RunJob" => none!(ov::run_job(e, &mut o)),
        "BaseOven.Cook" => none!(ov::cook(e, &mut o, arg_f32(v, "deltaTime")?)),
        "BaseOven.IncreaseCookTime" => none!(ov::increase_cook_time(e, &mut o, arg_f32(v, "amount")?)),
        "BaseOven.ConsumeFuel" => {
            let uid = item_arg(v, &o, "fuel")?.uid;
            none!(ov::consume_fuel(e, &mut o, uid))
        }
        "BaseOven.StartCooking" => none!(ov::start_cooking(e, &mut o)),
        "BaseOven.StopCooking" => none!(ov::stop_cooking(e, &mut o)),
        "BaseOven.OvenFull" | "ElectricOven.OvenFull" => none!(ov::oven_full(e, &mut o)),
        "ElectricOven.PauseCooking" => none!(ov::pause_cooking(e, &mut o)),
        "BaseOven.UpdateIsCooking" => none!(ov::update_is_cooking(e, &mut o)),
        "BaseOven.UpdateAutoState" => none!(ov::update_auto_state(e, &mut o)),
        "BaseOven.HasInputItems" => ov::has_input_items(e, &o).ret(),
        "ElectricOven.OnItemAddedOrRemoved" => none!(ov::on_item_added_or_removed(e, &mut o, &item()?, added()?)),
        "BaseOven.OnItemAddedOrRemoved" => none!(ov::base_on_item_added_or_removed(e, &mut o, &item()?, added()?)),
        "BaseOven.CookVisuals" => none!(ov::cook_visuals(e, &mut o)),
        "BaseOven.OnItemAddedOrRemovedVisualFood" => {
            none!(ov::on_item_added_or_removed_visual_food(e, &mut o, &item()?, added()?))
        }
        "BaseOven.ItemFilter" => ov::item_filter(e, &o, player, &item()?, arg_i32(v, "targetSlot")?).ret(),
        "BaseOven.GetIdealSlot" => ov::get_ideal_slot(e, &o, player, &item()?).ret(),
        "BaseOven.IsBurnableItem" => ov::is_burnable_item(e, &o, &item()?).ret(),
        "BaseOven.IsMaterialInput" => ov::is_material_input(e, &o, &item()?).ret(),
        "BaseOven.IsOutputItem" => ov::is_output_item(e, &o, &item()?).ret(),
        "BaseOven.get_cookingTemperature" => ov::cooking_temperature(e, &o).ret(),
        "BaseOven.GetSmeltingSpeed" => ov::smelting_speed(e, &o).ret(),
        "BaseOven.GetTemperature" => ov::get_temperature(e, &o, arg_i32(v, "slot")?).ret(),
        "BaseOven.IsAlwaysOn" => ov::is_always_on(e, &o).ret(),
        f if f.ends_with(".get_CanRunWithNoFuel") => ov::can_run_with_no_fuel(e, &o).ret(),
        f if f.ends_with(".get_AutomaticallyStartCooking") => ov::automatically_start_cooking(e, &o).ret(),
        f => return Err(format!("not ported: {f}")),
    };
    Ok(observe(env, &o, ret))
}

fn observe(env: OvenOracle, o: &Oven, ret: Option<Value>) -> Observed {
    let mut out = Observed { ret, calls: env.o.trace.calls, ..Default::default() };
    if env.v.pre.rng.is_some() {
        out.rng = Some(env.rng.s.map(i64::from));
    }
    let mut m = Map::new();
    m.insert("flags".into(), Value::from(o.flags));
    m.insert("inventory.temperature".into(), f32_val(o.temperature));
    m.insert("lastCookUpdate".into(), f32_val(o.last_cook));
    m.insert("lastCookVisualsUpdate".into(), f32_val(o.last_cook_visuals));
    let items: [Field<OvenItem>; 6] = [
        ("info.itemid", |i| Value::from(i.itemid)),
        ("amount", |i| Value::from(i.amount)),
        ("position", |i| Value::from(i.position)),
        ("flags", |i| Value::from(i.flags)),
        ("fuel", |i| f32_val(i.fuel)),
        ("cookTimeLeft", |i| f32_val(i.cook_time_left)),
    ];
    for (k, get) in items {
        m.insert(format!("inventory.itemList.*.{k}"), Value::Array(o.items.iter().map(get).collect()));
    }
    let cooking: [Field<CookingItem>; 6] = [
        ("itemInstanceID", |c| Value::from(c.item)),
        ("slotIndex", |c| Value::from(c.slot_index)),
        ("cookingProgress", |c| f32_val(c.progress)),
        ("itemID", |c| Value::from(c.itemid)),
        ("byproductItemID", |c| Value::from(c.byproduct_itemid)),
        ("initialStackSize", |c| Value::from(c.initial_stack)),
    ];
    for (k, get) in cooking {
        m.insert(format!("cookingItems.*.{k}"), Value::Array(o.cooking_items.iter().map(get).collect()));
    }
    out.nodes.insert(o.id, m);
    for (id, names) in env.inv {
        out.inv.insert(id, names.into_iter().collect());
    }
    out
}
