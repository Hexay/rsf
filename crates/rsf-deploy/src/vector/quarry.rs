//! Quarry vectors (`MiningQuarry.FuelCheck` / `ProcessResources`): the quarry node of `pre` with
//! its deposit, the fuel storage and hopper children's containers; after, the quarry's work
//! counters, flags and invokes, the switch's flags, both containers. A spent barrel stays listed
//! (amount 0, position -1: `Item.Remove` leaves it to `DoRemoves`); new items' uids are vanilla's.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use rsf_vectors::check::Observed;
use rsf_vectors::format::{f32_of, f32_val};
use rsf_vectors::{Node, Trace, Vector};
use serde_json::{Map, Value};

use super::item_info::read;
use super::oracle::{Oracle, UNRECORDED};
use crate::env::Env;
use crate::quarry::{self as q, Deposit, Entry, QuarryDef, QuarryEnv};

const KNOWN: [&str; 2] = ["MiningQuarry.ProcessResources", "MiningQuarry.FuelCheck"];
const ON: i64 = 2;
const RES: &str = "_linkedDeposit._resources.*.";

/// shortname → itemid, itemid → stackable (out/truth/26139947 items.json).
fn items() -> &'static (HashMap<String, i32>, HashMap<i32, i32>) {
    static DB: OnceLock<(HashMap<String, i32>, HashMap<i32, i32>)> = OnceLock::new();
    DB.get_or_init(|| {
        let (mut by_name, mut stack) = (HashMap::new(), HashMap::new());
        for i in read("items.json").as_ref().and_then(Value::as_array).into_iter().flatten() {
            let (Some(id), Some(name)) = (i.get("itemid").and_then(Value::as_i64), i.get("shortname").and_then(Value::as_str)) else { continue };
            by_name.insert(name.to_owned(), id as i32);
            stack.insert(id as i32, i.get("stackable").and_then(Value::as_i64).unwrap_or(1) as i32);
        }
        (by_name, stack)
    })
}

#[derive(Debug, Clone)]
struct It {
    itemid: i32,
    amount: i32,
    position: i32,
}

#[derive(Debug, Clone)]
struct Inv {
    id: u64,
    capacity: i32,
    items: Vec<It>,
}

fn ints(n: &Node, k: &str) -> Vec<i64> {
    n.v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default()
}

fn floats(n: &Node, k: &str) -> Vec<f32> {
    n.v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(f32_of).collect()).unwrap_or_default()
}

fn float(n: &Node, k: &str) -> Result<f32, String> {
    n.v.get(k).and_then(f32_of).ok_or_else(|| format!("{k} not recorded"))
}

fn flag(n: &Node, k: &str) -> bool {
    n.v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

fn inv_of(v: &Vector, n: &Node, k: &str) -> Result<Inv, String> {
    let id = n.v.get(k).and_then(Value::as_u64).ok_or_else(|| format!("{k} not recorded"))?;
    let c = v.pre.node(id).ok_or_else(|| format!("{k} node not in the graph"))?;
    let (ids, amounts, pos) = (ints(c, "inventory.itemList.*.info.itemid"), ints(c, "inventory.itemList.*.amount"), ints(c, "inventory.itemList.*.position"));
    let items = ids.iter().zip(&amounts).zip(&pos).map(|((&i, &a), &p)| It { itemid: i as i32, amount: a as i32, position: p as i32 }).collect();
    let capacity = c.v.get("inventory.capacity").and_then(Value::as_i64).ok_or("hopper capacity not recorded")? as i32;
    Ok(Inv { id, capacity, items })
}

fn inv_fields(inv: &Inv) -> Map<String, Value> {
    let col = |f: fn(&It) -> i32| Value::from(inv.items.iter().map(f).collect::<Vec<_>>());
    let mut m = Map::new();
    m.insert("inventory.itemList.*.info.itemid".into(), col(|i| i.itemid));
    m.insert("inventory.itemList.*.amount".into(), col(|i| i.amount));
    m.insert("inventory.itemList.*.position".into(), col(|i| i.position));
    m
}

fn deposit_of(n: &Node) -> Option<Deposit> {
    let ids = ints(n, &format!("{RES}type.itemid"));
    if n.v.get(&format!("{RES}type.itemid")).is_none_or(Value::is_null) {
        return None;
    }
    let (eff, amt, start, need, done) = (floats(n, &format!("{RES}efficiency")), ints(n, &format!("{RES}amount")), ints(n, &format!("{RES}startAmount")), floats(n, &format!("{RES}workNeeded")), floats(n, &format!("{RES}workDone")));
    let (spawn, liquid) = (ints(n, &format!("{RES}spawnType")), n.v.get(&format!("{RES}isLiquid")).and_then(Value::as_array).cloned().unwrap_or_default());
    let entries = (0..ids.len())
        .map(|i| Entry {
            itemid: ids[i] as i32,
            efficiency: eff[i],
            amount: amt[i] as i32,
            start_amount: start[i] as i32,
            work_needed: need[i],
            work_done: done[i],
            spawn_type: spawn[i] as i32,
            liquid: liquid[i].as_bool().unwrap_or(false),
        })
        .collect();
    Some(Deposit { entries, ..Deposit::default() })
}

struct Harness<'a> {
    oracle: Oracle<'a>,
    fuel: Inv,
    hopper: Inv,
    flags: i64,
    switch: Option<(u64, i64)>,
    inv: Option<Vec<String>>,
}

impl Env for Harness<'_> {
    fn can_build(&mut self, _: u64) -> bool {
        false
    }
    fn trace(&mut self) -> Option<&mut Trace> {
        Some(&mut self.oracle.trace)
    }
}

impl QuarryEnv for Harness<'_> {
    fn use_diesel(&mut self) -> bool {
        let diesel = items().0.get("diesel_barrel").copied();
        let Some(it) = self.fuel.items.iter_mut().find(|i| Some(i.itemid) == diesel && i.position >= 0) else { return false };
        if it.amount < 1 {
            return false;
        }
        it.amount -= 1;
        if it.amount <= 0 {
            (it.amount, it.position) = (0, -1);
        }
        true
    }

    fn to_hopper(&mut self, itemid: i32, mut amount: i32) -> bool {
        let max = items().1.get(&itemid).copied().unwrap_or(1);
        loop {
            let stack = self.hopper.items.iter_mut().filter(|i| i.itemid == itemid && i.position >= 0 && max > 1 && i.amount < max).max_by_key(|i| i.position);
            let Some(s) = stack else { break };
            let n = (max - s.amount).min(amount);
            s.amount += n;
            amount -= n;
            if amount <= 0 {
                return true;
            }
        }
        let taken: HashSet<i32> = self.hopper.items.iter().map(|i| i.position).collect();
        let Some(slot) = (0..self.hopper.capacity).find(|p| !taken.contains(p)) else { return false };
        self.hopper.items.push(It { itemid, amount, position: slot });
        true
    }

    fn set_on(&mut self, on: bool) {
        let set = |f: i64| if on { f | ON } else { f & !ON };
        self.flags = set(self.flags);
        if let Some((_, f)) = &mut self.switch {
            *f = set(*f);
        }
        if let Some(inv) = &mut self.inv {
            inv.retain(|n| n != "ProcessResources");
            if on {
                inv.push("ProcessResources".into());
            }
            inv.sort();
        }
    }
}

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

fn check(v: &Vector, probed: &HashSet<String>) -> Result<Observed, String> {
    let n = v.this().ok_or("no this node")?;
    let id = v.ent.ok_or("no this id")?;
    let def = QuarryDef {
        work_to_add: float(n, "workToAdd")?,
        work_per_fuel: float(n, "workPerFuel")?,
        can_extract_liquid: flag(n, "canExtractLiquid"),
        can_extract_solid: flag(n, "canExtractSolid"),
    };
    let mut pending = float(n, "pendingWork")?;
    let switch = n.v.get("engineSwitchPrefab.instance").and_then(Value::as_u64).and_then(|s| Some((s, v.pre.node(s)?.v.get("flags")?.as_i64()?)));
    let mut h = Harness {
        oracle: Oracle::new(v, probed),
        fuel: inv_of(v, n, "fuelStoragePrefab.instance")?,
        hopper: inv_of(v, n, "hopperPrefab.instance")?,
        flags: n.v.get("flags").and_then(Value::as_i64).unwrap_or(0),
        switch,
        inv: n.inv.clone(),
    };
    let mut deposit = deposit_of(n);
    let ret = if v.f == "MiningQuarry.FuelCheck" {
        Some(Value::Bool(q::fuel_check(&mut h, id, &def, &mut pending)))
    } else {
        q::process_resources(&mut h, id, &def, &mut pending, deposit.as_mut());
        None
    };
    let mut m = Map::new();
    m.insert("flags".into(), Value::from(h.flags));
    m.insert("pendingWork".into(), f32_val(pending));
    if let Some(d) = &deposit {
        m.insert(format!("{RES}workDone"), Value::from(d.entries.iter().map(|e| f32_val(e.work_done)).collect::<Vec<_>>()));
    }
    let mut o = Observed { ret, calls: h.oracle.trace.calls, ..Default::default() };
    o.nodes.insert(id, m);
    if let Some(inv) = h.inv {
        o.inv.insert(id, inv);
    }
    if let Some((s, f)) = h.switch {
        o.nodes.insert(s, Map::from_iter([("flags".to_string(), Value::from(f))]));
    }
    o.nodes.insert(h.fuel.id, inv_fields(&h.fuel));
    o.nodes.insert(h.hopper.id, inv_fields(&h.hopper));
    Ok(o)
}
