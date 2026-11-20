//! Doors vectors: every door and closer node of `pre` built, the port run on `this`, their modelled
//! fields and invokes after. The oracle's `set_flag` re-enters `on_flags_changed` as the engine's
//! `SetFlag` does.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use rsf_vectors::check::Observed;
use rsf_vectors::{Node, Trace, Vector};
use serde_json::{Map, Value};

use super::doors_push as push;
use super::oracle::{Oracle, UNRECORDED};
use crate::doors::{self, Closer, Door, DoorDef, DoorEnv, slot};
use crate::env::{Env, Ret};

const KNOWN: [&str; 11] = [
    "Door.SetOpen", "Door.CloseRequest", "Door.ForceOpenNPCDoor", "Door.SetLocked", "Door.OnFlagsChanged", "Door.HasSlot",
    "Door.InitializeNpcInteraction", "Door.get_IsNpcOpenable", "Door.GetPlayerLockPermission", "DoorCloser.Think",
    "DoorCloser.SendClose",
];

pub fn run(v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
    if !KNOWN.contains(&v.f.as_str()) && !push::FNS.contains(&v.f.as_str()) {
        return None;
    }
    Some(check(v, probed))
}

fn check(v: &Vector, probed: &HashSet<String>) -> Result<Observed, String> {
    let id = v.ent.ok_or("no this id")?;
    // OnFlagsChanged's nav gates and room occlusion (engine) ask IsNpcOpenable on an Open change
    if v.f == "Door.OnFlagsChanged" && v.calls.iter().any(|c| c.f == "Door.get_IsNpcOpenable") {
        return Err("nav gate callees (engine)".into());
    }
    let mut env = DoorOracle::new(v, probed);
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call(&mut env, v, id)));
    let ret = run.unwrap_or_else(|e| match e.downcast_ref::<String>() {
        Some(m) if m.starts_with(UNRECORDED) => Err(m.clone()),
        _ => std::panic::resume_unwind(e),
    })?;
    Ok(env.observe(ret))
}

fn arg_i32(v: &Vector, k: &str) -> Result<i32, String> {
    v.args.get(k).and_then(Value::as_i64).map(|x| x as i32).ok_or_else(|| format!("arg {k}"))
}

fn arg_bool(v: &Vector, k: &str) -> Result<bool, String> {
    v.args.get(k).and_then(Value::as_bool).ok_or_else(|| format!("arg {k}"))
}

fn call(env: &mut DoorOracle, v: &Vector, id: u64) -> Result<Option<Value>, String> {
    if v.f == "DoorCloser.SendClose" {
        let c = env.closer_node(id).ok_or("no closer node")?;
        let parent = env.node(id).map_or(0, |n| u64_of(n, "parentEntity.uid"));
        let mut door = env.door_node(parent);
        doors::send_close(env, &c, door.as_mut());
        env.keep(door);
        return Ok(None);
    }
    if v.f == "DoorCloser.Think" {
        let c = env.closer_node(id).ok_or("no closer node")?;
        doors::think(env, &c);
        return Ok(None);
    }
    if push::FNS.contains(&v.f.as_str()) {
        let n = env.node(id).ok_or("no door node")?;
        let mut d = push::door_of(n)?;
        match v.f.as_str() {
            "Door.OnObjects" => {
                let (kind, active, contents) = push::inputs(v, n)?;
                doors::push::on_objects(env, &mut d, &kind, active, &contents, &[]);
            }
            "Door.EnableVehiclePhysBoxes" => doors::push::enable_vehicle_phys_boxes(env, &d),
            "Door.DisableVehiclePhysBox" => doors::push::disable_vehicle_phys_box(env, &d),
            _ => doors::push::stop_checking_for_blockages(env, &d),
        }
        env.keep(Some(d));
        return Ok(None);
    }
    let mut d = env.door_node(id).ok_or("no door node")?;
    let ret = match v.f.as_str() {
        "Door.SetOpen" => {
            doors::set_open(env, &mut d, arg_bool(v, "open")?, arg_bool(v, "suppressBlockageChecks")?);
            None
        }
        "Door.CloseRequest" => {
            doors::close_request(env, &mut d);
            None
        }
        "Door.ForceOpenNPCDoor" => {
            doors::force_open_npc_door(env, &mut d);
            None
        }
        "Door.SetLocked" => {
            doors::set_locked(env, &mut d, arg_bool(v, "locked")?);
            None
        }
        "Door.OnFlagsChanged" => {
            doors::on_flags_changed(env, &mut d, arg_i32(v, "old")?, arg_i32(v, "next")?);
            None
        }
        "Door.HasSlot" => doors::has_slot(env, &d, arg_i32(v, "slot")?).ret(),
        "Door.InitializeNpcInteraction" => {
            doors::initialize_npc_interaction(env, &mut d);
            None
        }
        "Door.get_IsNpcOpenable" => doors::is_npc_openable(env, &d).ret(),
        "Door.GetPlayerLockPermission" => {
            let p = v.args.get("player").and_then(Value::as_u64).ok_or("arg player")?;
            doors::get_player_lock_permission(env, &d, p).ret()
        }
        f => return Err(format!("not ported: {f}")),
    };
    env.keep(Some(d));
    Ok(ret)
}

fn u64_of(n: &Node, k: &str) -> u64 {
    n.v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

fn bool_of(n: &Node, k: &str) -> Result<bool, String> {
    n.v.get(k).and_then(Value::as_bool).ok_or_else(|| format!("{}#{:?}.{k} not recorded", n.ty, n.id))
}

/// A float field, recorded as its bits (`"0x…"`).
fn f32_of(n: &Node, k: &str) -> Result<f32, String> {
    let s = n.v.get(k).and_then(Value::as_str).and_then(|s| s.strip_prefix("0x")).ok_or_else(|| format!("{k} not recorded"))?;
    u32::from_str_radix(s, 16).map(f32::from_bits).map_err(|e| format!("{k}: {e}"))
}

fn slots(n: &Node) -> Vec<u64> {
    n.v.get("entitySlots.*.uid").and_then(Value::as_array).map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0)).collect()).unwrap_or_default()
}

fn door_of(n: &Node) -> Result<Door, String> {
    let def = DoorDef {
        can_npc_open: bool_of(n, "canNpcOpen")?,
        can_hand_open: bool_of(n, "canHandOpen")?,
        is_security_door: bool_of(n, "isSecurityDoor")?,
        can_take_lock: bool_of(n, "canTakeLock")?,
        can_take_closer: bool_of(n, "canTakeCloser")?,
        can_take_knocker: bool_of(n, "canTakeKnocker")?,
        check_phys_boxes_on_open: bool_of(n, "checkPhysBoxesOnOpen")?,
        vehicle_push_boxes: bool_of(n, "HasVehiclePushBoxes")?,
        open_anim_length: f32_of(n, "openAnimLength")?,
        close_anim_length: f32_of(n, "closeAnimLength")?,
    };
    let mut d = Door::new(n.id.ok_or("node id")?, def);
    d.flags = n.v.get("flags").and_then(Value::as_i64).unwrap_or(0) as i32;
    d.anim_open = bool_of(n, "animatorIsOpen")?;
    d.anim_needs_init = bool_of(n, "animatorNeedsInitializing")?;
    Ok(d)
}

struct DoorOracle<'a> {
    o: Oracle<'a>,
    v: &'a Vector,
    inv: BTreeMap<u64, BTreeSet<String>>,
    doors: BTreeMap<u64, Door>,
    /// `ToggleVehiclePushBoxes`' last state per door.
    boxes: BTreeMap<u64, bool>,
}

impl<'a> DoorOracle<'a> {
    fn new(v: &'a Vector, probed: &HashSet<String>) -> Self {
        let inv = v.pre.nodes.iter().filter_map(|n| Some((n.id?, n.inv.iter().flatten().cloned().collect()))).collect();
        Self { o: Oracle::new(v, probed), v, inv, doors: BTreeMap::new(), boxes: BTreeMap::new() }
    }

    fn node(&self, id: u64) -> Option<&'a Node> {
        self.v.pre.node(id)
    }

    fn door_node(&self, id: u64) -> Option<Door> {
        let n = self.node(id)?;
        n.v.get("canNpcOpen").is_some_and(|x| !x.is_null()).then(|| door_of(n).ok()).flatten()
    }

    fn closer_node(&self, id: u64) -> Option<Closer> {
        let n = self.node(id).filter(|n| n.ty == "DoorCloser")?;
        let has_children = n.v.get("children").and_then(Value::as_array).is_some_and(|a| !a.is_empty());
        Some(Closer { id, has_children, delay: f32_of(n, "delay").ok()? })
    }

    fn keep(&mut self, d: Option<Door>) {
        if let Some(d) = d {
            self.doors.insert(d.id, d);
        }
    }

    fn observe(self, ret: Option<Value>) -> Observed {
        let mut o = Observed { ret, calls: self.o.trace.calls, ..Default::default() };
        for (id, d) in &self.doors {
            let mut m = Map::new();
            m.insert("flags".into(), Value::from(d.flags));
            m.insert("canNpcOpen".into(), Value::from(d.can_npc_open));
            m.insert("animatorIsOpen".into(), Value::from(d.anim_open));
            m.insert("animatorNeedsInitializing".into(), Value::from(d.anim_needs_init));
            if let (Some(&on), Some(n)) = (self.boxes.get(id), self.v.pre.node(*id)) {
                m.extend(push::toggled(n, on));
            }
            o.nodes.insert(*id, m);
        }
        for (id, names) in self.inv {
            o.inv.insert(id, names.into_iter().collect());
        }
        o
    }
}

impl Env for DoorOracle<'_> {
    fn can_build(&mut self, _player: u64) -> bool {
        std::panic::panic_any(format!("{UNRECORDED}BasePlayer.CanBuild"))
    }

    fn trace(&mut self) -> Option<&mut Trace> {
        Some(&mut self.o.trace)
    }

    fn answer(&mut self, f: &str) -> Option<Value> {
        self.o.answer(f)
    }
}

impl DoorEnv for DoorOracle<'_> {
    fn set_flag(&mut self, d: &mut Door, flag: i32, on: bool, _network: bool) {
        let old = d.flags;
        let new = if on { old | flag } else { old & !flag };
        if new != old {
            d.flags = new;
            doors::on_flags_changed(self, d, old, new);
        }
    }

    fn invoke(&mut self, ent: u64, method: &'static str, _delay: f32) {
        self.inv.entry(ent).or_default().insert(method.to_string());
    }

    fn cancel_invoke(&mut self, ent: u64, method: &'static str) {
        self.inv.entry(ent).or_default().remove(method);
    }

    fn toggle_vehicle_push_boxes(&mut self, d: &Door, on: bool) {
        self.boxes.insert(d.id, on);
    }

    fn closer(&mut self, d: &Door) -> Option<Closer> {
        let n = self.node(d.id)?;
        let id = slots(n).get(slot::UPPER_MODIFIER as usize).copied().filter(|&x| x != 0)?;
        self.closer_node(id)
    }

    fn lock(&mut self, d: &Door) -> Option<u64> {
        slots(self.node(d.id)?).first().copied().filter(|&x| x != 0)
    }

    fn lock_permission(&mut self, _lock: u64, _player: u64) -> bool {
        match self.answer("BaseLock.GetPlayerLockPermission").and_then(|v| v.as_bool()) {
            Some(b) => b,
            None => std::panic::panic_any(format!("{UNRECORDED}BaseLock.GetPlayerLockPermission")),
        }
    }
}
