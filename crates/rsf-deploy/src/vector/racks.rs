//! WeaponRack vectors: the rack (`gridSlots`, cell references, inventory) and the player's
//! containers built from `pre`, the port run, the rack's slots and every container written back.

use std::collections::HashSet;

use rsf_vectors::check::Observed;
use rsf_vectors::format::{f32_of, f32_val};
use rsf_vectors::{Node, Vector};
use serde_json::{Map, Value};

use super::item_info;
use super::oracle::UNRECORDED;
use super::racks_env::{BELT, MAIN, RACK, RackOracle, WEAR};
use crate::env::Ret;
use crate::racks::{self, Rack, RackDef, Slot};

const KNOWN: [&str; 4] = ["WeaponRack.MountWeapon", "WeaponRack.GivePlayerWeapon", "WeaponRack.GivePlayerAllWeapons", "WeaponRack.UnloadWeapon"];

pub fn run(v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
    if !KNOWN.contains(&v.f.as_str()) {
        return None;
    }
    let Some(truth) = item_info::truth() else { return Some(Err("out/truth/26139947/racks.json missing (task truth)".into())) };
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(v, probed, truth)));
    Some(run.unwrap_or_else(|e| match e.downcast_ref::<String>() {
        Some(m) if m.starts_with(UNRECORDED) => Err(m.clone()),
        _ => std::panic::resume_unwind(e),
    }))
}

fn arr<'a>(n: &'a Node, k: &str) -> Result<&'a Vec<Value>, String> {
    n.v.get(k).and_then(Value::as_array).ok_or_else(|| format!("{k} not recorded"))
}

fn int(v: &Value) -> i32 {
    v.as_i64().unwrap_or(0) as i32
}

fn field(n: &Node, k: &str) -> i32 {
    n.v.get(k).map_or(0, int)
}

fn rack_of(n: &Node) -> Result<Rack, String> {
    let def = RackDef {
        kind: field(n, "Type"),
        capacity: field(n, "Capacity"),
        grid_x: field(n, "GridCellCountX"),
        grid_y: field(n, "GridCellCountY"),
        custom: field(n, "CustomRackType"),
    };
    let mut r = Rack::new(n.id.ok_or("node id")?, def);
    let col = |k: &str| arr(n, &format!("gridSlots.*.{k}"));
    let (used, inv) = (col("Used")?, col("InventoryIndex")?);
    for (i, s) in r.slots.iter_mut().enumerate() {
        let at = |c: &Vec<Value>| c.get(i).cloned().unwrap_or(Value::Null);
        let f = |k: &str| col(k).ok().and_then(|c| f32_of(&at(c))).unwrap_or(0.0);
        let g = |k: &str| col(k).map_or(0, |c| int(&at(c)));
        *s = Slot {
            used: at(used).as_bool().unwrap_or(false),
            item_def: g("ItemDef.itemid"),
            client_item_id: g("ClientItemID"),
            client_skin: 0,
            ammo_def: g("AmmoItemDef.itemid"),
            ammo_item_id: g("AmmoItemID"),
            ammo_count: g("AmmoCount"),
            ammo_max: g("AmmoMax"),
            condition: f("Condition"),
            inventory_index: int(&at(inv)),
            grid_slot_index: g("GridSlotIndex"),
            rotation: g("Rotation"),
            reload_time: f("ReloadTime"),
            ammo_types: g("AmmoTypes"),
        };
    }
    for (c, v) in r.cells.iter_mut().zip(arr(n, "gridCellSlotReferences.*.InventoryIndex")?) {
        *c = v.as_i64().map(|i| i as usize);
    }
    Ok(r)
}

fn arg(v: &Vector, k: &str) -> Result<i64, String> {
    v.args.get(k).and_then(Value::as_i64).ok_or_else(|| format!("arg {k}"))
}

fn flag(v: &Vector, k: &str) -> Result<bool, String> {
    v.args.get(k).and_then(Value::as_bool).ok_or_else(|| format!("arg {k}"))
}

fn check(v: &Vector, probed: &HashSet<String>, truth: &'static racks::defs::RackTruth) -> Result<Observed, String> {
    let id = v.ent.ok_or("no this id")?;
    let mut r = rack_of(v.pre.node(id).ok_or("no rack node")?)?;
    let mut env = RackOracle::new(v, probed, truth)?;
    let player = v.args.get("player").and_then(Value::as_u64).unwrap_or(0);
    let ret = match v.f.as_str() {
        "WeaponRack.MountWeapon" => {
            let parent = v.args.get("item.parent.uid").and_then(Value::as_u64).ok_or("item not recorded")?;
            let uid = env.item_at(parent, arg(v, "item.position")? as i32).ok_or("item not found")?;
            let (cell, rot) = (arg(v, "gridCellIndex")? as i32, arg(v, "rotation")? as i32);
            racks::mount_weapon(&mut env, &mut r, uid, player, cell, rot, flag(v, "sendUpdate")?).ret()
        }
        "WeaponRack.GivePlayerWeapon" => {
            let (mount, belt) = (arg(v, "mountSlotIndex")? as i32, arg(v, "playerBeltIndex")? as i32);
            racks::give_player_weapon(&mut env, &mut r, player, mount, belt, flag(v, "tryHold")?, flag(v, "sendUpdate")?);
            None
        }
        "WeaponRack.GivePlayerAllWeapons" => {
            racks::give_player_all_weapons(&mut env, &mut r, player, arg(v, "mountSlotIndex")? as i32);
            None
        }
        "WeaponRack.UnloadWeapon" => {
            racks::unload_weapon(&mut env, &mut r, player, arg(v, "mountSlotIndex")? as i32);
            None
        }
        f => return Err(format!("not ported: {f}")),
    };
    Ok(observe(env, &r, ret))
}

fn opt(i: i32) -> Value {
    if i == 0 { Value::Null } else { Value::from(i) }
}

/// A `gridSlots.*.<field>` column and its value of a slot.
type Column = (&'static str, fn(&Slot) -> Value);

fn observe(env: RackOracle, r: &Rack, ret: Option<Value>) -> Observed {
    let mut o = Observed { ret, calls: env.o.trace.calls.clone(), ..Default::default() };
    let mut m = Map::new();
    let cols: [Column; 13] = [
        ("Used", |s| Value::from(s.used)),
        ("ItemDef.itemid", |s| opt(s.item_def)),
        ("ClientItemID", |s| Value::from(s.client_item_id)),
        ("AmmoItemDef.itemid", |s| opt(s.ammo_def)),
        ("AmmoItemID", |s| Value::from(s.ammo_item_id)),
        ("AmmoCount", |s| Value::from(s.ammo_count)),
        ("AmmoMax", |s| Value::from(s.ammo_max)),
        ("Condition", |s| f32_val(s.condition)),
        ("InventoryIndex", |s| Value::from(s.inventory_index)),
        ("GridSlotIndex", |s| Value::from(s.grid_slot_index)),
        ("Rotation", |s| Value::from(s.rotation)),
        ("ReloadTime", |s| f32_val(s.reload_time)),
        ("AmmoTypes", |s| Value::from(s.ammo_types)),
    ];
    for (k, get) in cols {
        m.insert(format!("gridSlots.*.{k}"), Value::Array(r.slots.iter().map(get).collect()));
    }
    let cells = r.cells.iter().map(|c| c.and_then(|s| r.slots.get(s)).map_or(Value::Null, |s| Value::from(s.inventory_index)));
    m.insert("gridCellSlotReferences.*.InventoryIndex".into(), Value::Array(cells.collect()));
    if let Some(n) = env.node(r.id) {
        env.bags.write(n, RACK, &mut m);
    }
    o.nodes.insert(r.id, m);
    for n in &env.v.pre.nodes {
        let Some(id) = n.id.filter(|&id| id != r.id) else { continue };
        let mut m = Map::new();
        for p in [BELT, MAIN, WEAR] {
            env.bags.write(n, p, &mut m);
        }
        if let Some(&c) = env.contents.get(&id) {
            m.insert("primaryMagazine.contents".into(), Value::from(c));
        }
        if !m.is_empty() {
            o.nodes.insert(id, m);
        }
    }
    o
}
