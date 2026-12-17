//! Mannequin vectors: ItemFilter (the mannequin's inventory, the item's definition), poses and
//! ClearEquipping. Server_RequestSwap's player comes in the RPCMessage, which the probe can't
//! graph: those vectors skip (the world check compares the swap).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use rsf_vectors::check::Observed;
use rsf_vectors::{Node, Trace, Vector};
use serde_json::{Map, Value};

use super::item_info;
use super::oracle::{Oracle, UNRECORDED};
use crate::env::{Env, Ret};
use crate::racks::{self, Mannequin, MannequinEnv, To};

const KNOWN: [&str; 4] = ["Mannequin.ItemFilter", "Mannequin.Server_ChangePose", "Mannequin.ClearEquipping", "Mannequin.Server_RequestSwap"];

pub fn run(v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
    if !KNOWN.contains(&v.f.as_str()) {
        return None;
    }
    if v.f == "Mannequin.Server_RequestSwap" {
        return Some(Err("the RPCMessage's player is not graphed (world check)".into()));
    }
    let Some(truth) = item_info::truth() else { return Some(Err("out/truth/26139947/racks.json missing (task truth)".into())) };
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(v, probed, truth)));
    Some(run.unwrap_or_else(|e| match e.downcast_ref::<String>() {
        Some(m) if m.starts_with(UNRECORDED) => Err(m.clone()),
        _ => std::panic::resume_unwind(e),
    }))
}

fn int(n: &Node, k: &str) -> i32 {
    n.v.get(k).and_then(Value::as_i64).unwrap_or(0) as i32
}

fn check(v: &Vector, probed: &HashSet<String>, truth: &'static racks::defs::RackTruth) -> Result<Observed, String> {
    let id = v.ent.ok_or("no this id")?;
    let n = v.pre.node(id).ok_or("no mannequin node")?;
    let mut m = Mannequin {
        id,
        flags: int(n, "flags"),
        pose: int(n, "__sync_PoseIndex"),
        poses: n.v.get("prefabID").and_then(Value::as_u64).and_then(item_info::mannequin_poses).ok_or("prefab's AvailablePoses not in truth entities.json")?,
        capacity: int(n, "inventory.capacity"),
    };
    let ids = n.v.get("inventory.itemList.*.info.itemid").and_then(Value::as_array).cloned().unwrap_or_default();
    let pos = n.v.get("inventory.itemList.*.position").and_then(Value::as_array).cloned().unwrap_or_default();
    let slots = ids.iter().zip(&pos).filter_map(|(i, p)| Some((p.as_i64()? as i32, i.as_i64()? as i32))).collect();
    let inv = v.pre.nodes.iter().filter_map(|n| Some((n.id?, n.inv.iter().flatten().cloned().collect()))).collect();
    let mut env = Oracle2 { o: Oracle::new(v, probed), truth, slots, inv };
    let ret = match v.f.as_str() {
        "Mannequin.ItemFilter" => {
            let itemid = v.args.get("item.info.itemid").and_then(Value::as_i64).ok_or("item not recorded")? as i32;
            let player = v.args.get("player").and_then(Value::as_u64).unwrap_or(0);
            let target = v.args.get("targetSlot").and_then(Value::as_i64).ok_or("arg targetSlot")? as i32;
            racks::item_filter(&mut env, &m, player, itemid, target).ret()
        }
        // the RPCMessage's player: the one CanBuild is asked of
        "Mannequin.Server_ChangePose" => {
            let player = v.calls.iter().find(|c| c.f == "BasePlayer.CanBuild").and_then(|c| c.ent).ok_or("no CanBuild callee")?;
            racks::change_pose(&mut env, &mut m, player);
            None
        }
        _ => {
            racks::clear_equipping(&mut env, &mut m);
            None
        }
    };
    let mut o = Observed { ret, calls: env.o.trace.calls, ..Default::default() };
    let mut out = Map::new();
    out.insert("flags".into(), Value::from(m.flags));
    out.insert("__sync_PoseIndex".into(), Value::from(m.pose));
    o.nodes.insert(id, out);
    for (id, names) in env.inv {
        o.inv.insert(id, names.into_iter().collect());
    }
    Ok(o)
}

struct Oracle2<'a> {
    o: Oracle<'a>,
    truth: &'static racks::defs::RackTruth,
    /// The mannequin inventory: (position, itemid).
    slots: Vec<(i32, i32)>,
    inv: BTreeMap<u64, BTreeSet<String>>,
}

fn unmodelled(what: &str) -> ! {
    std::panic::panic_any(format!("{UNRECORDED}{what}"))
}

impl Env for Oracle2<'_> {
    fn can_build(&mut self, player: u64) -> bool {
        self.o.can_build(player)
    }

    fn trace(&mut self) -> Option<&mut Trace> {
        Some(&mut self.o.trace)
    }

    fn answer(&mut self, f: &str) -> Option<Value> {
        self.o.answer(f)
    }
}

impl MannequinEnv for Oracle2<'_> {
    fn wear(&mut self, _player: u64, _i: i32) -> Option<(u64, i32)> {
        unmodelled("player wear")
    }

    fn slot(&mut self, _m: u64, i: i32) -> Option<(u64, i32)> {
        self.slots.iter().find(|s| s.0 == i).map(|s| (0, s.1))
    }

    fn remove_from_container(&mut self, _uid: u64) {
        unmodelled("item moves")
    }

    fn move_to(&mut self, _uid: u64, _m: u64, _player: u64, _to: To, _slot: i32) -> bool {
        unmodelled("item moves")
    }

    fn drop(&mut self, _m: u64, _uid: u64) {
        unmodelled("item moves")
    }

    fn is_attire(&mut self, itemid: i32) -> bool {
        item_info::info(itemid).is_some_and(|i| i.attire)
    }

    fn block_from_mannequin(&mut self, itemid: i32) -> bool {
        item_info::info(itemid).is_some_and(|i| i.block_from_mannequin)
    }

    fn wearable(&mut self, itemid: i32) -> Option<(i32, i32)> {
        self.truth.wear.get(&itemid).map(|w| (w.over, w.under))
    }

    fn is_backpack(&mut self, itemid: i32) -> bool {
        item_info::info(itemid).is_some_and(|i| i.backpack)
    }

    /// The mannequin's `onlyAcceptCategory` is All.
    fn category_ok(&mut self, _m: u64, _itemid: i32) -> bool {
        true
    }

    fn can_loot(&mut self, _m: u64, _player: u64) -> bool {
        unmodelled("CanBeLooted")
    }

    fn lock_refuses(&mut self, _m: u64, _player: u64) -> bool {
        false
    }

    fn toast_locked(&mut self, _player: u64) {}

    fn effect(&mut self, _m: u64, _player: u64, _equip: bool) {}

    fn set_flag(&mut self, m: &mut Mannequin, flag: i32, on: bool) {
        m.flags = if on { m.flags | flag } else { m.flags & !flag };
    }

    fn invoke(&mut self, m: u64, method: &'static str, _delay: f32) {
        self.inv.entry(m).or_default().insert(method.into());
    }

    fn queue_pose(&mut self, m: u64) {
        self.inv.entry(m).or_default().insert("SendPackedSyncVarQueue".into());
    }
}
