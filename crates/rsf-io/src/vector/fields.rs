//! Node state ↔ vanilla's field names and probe encodings (ints, bools, floats as bits).

use serde_json::{Map, Value};

use crate::graph::{IoType, Node, Slot};
use crate::kind::Kind;
use rsf_vectors::format::{f32_of, f32_val};

pub const IN_ID: &str = "inputs.*.connectedTo.entityRef.uid";
pub const IN_SLOT: &str = "inputs.*.connectedToSlot";
pub const IN_TYPE: &str = "inputs.*.type";
pub const IN_MAIN: &str = "inputs.*.mainPowerSlot";
pub const IN_ROOT: &str = "inputs.*.rootConnectionsOnly";
pub const OUT_ID: &str = "outputs.*.connectedTo.entityRef.uid";
pub const OUT_SLOT: &str = "outputs.*.connectedToSlot";
pub const OUT_TYPE: &str = "outputs.*.type";

fn i(v: &Map<String, Value>, k: &str) -> Option<i32> {
    v.get(k)?.as_i64().map(|x| x as i32)
}

fn f(v: &Map<String, Value>, k: &str) -> Option<f32> {
    f32_of(v.get(k)?)
}

fn b(v: &Map<String, Value>, k: &str) -> Option<bool> {
    v.get(k)?.as_bool()
}

fn list<'a>(v: &'a Map<String, Value>, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn slots(v: &Map<String, Value>, ids: &str, to: &str, ty: &str, main: Option<&str>, root: Option<&str>) -> Result<Vec<Slot>, String> {
    let ids = list(v, ids);
    let at = |k: Option<&str>, n: usize| k.and_then(|k| list(v, k).get(n)).cloned().unwrap_or(Value::Null);
    ids.iter()
        .enumerate()
        .map(|(n, id)| {
            let ty = at(Some(ty), n).as_i64().and_then(IoType::from_i64).ok_or("slot type")?;
            Ok(Slot {
                connected: id.as_u64().filter(|&x| x != 0),
                connected_to_slot: at(Some(to), n).as_i64().unwrap_or(0) as i32,
                ty,
                main_power_slot: at(main, n).as_bool().unwrap_or(false),
                root_connections_only: at(root, n).as_bool().unwrap_or(false),
            })
        })
        .collect()
}

/// A node from its probe fields; `kind` is the class default, overwritten by what `v` holds.
pub fn node(id: u64, ty: &str, mut kind: Kind, v: &Map<String, Value>) -> Result<Node, String> {
    let need_i = |k: &str| i(v, k).ok_or(format!("{ty}.{k} missing"));
    match &mut kind {
        Kind::Generator(g) => {
            g.electric_amount = f(v, "electricAmount").unwrap_or(g.electric_amount);
            g.required_powergrid_stage = i(v, "requiredPowergridStage").unwrap_or(0);
            g.if_powergrid_disabled = i(v, "ifPowergridDisabled").unwrap_or(0);
            g.current_powergrid_stage = i(v, "currentPowergridStage").unwrap_or(0);
        }
        Kind::Battery(bt) => {
            bt.max_output = need_i("maxOutput")?;
            bt.max_capactiy_seconds = f(v, "maxCapactiySeconds").ok_or("maxCapactiySeconds")?;
            bt.rust_watt_seconds = f(v, "rustWattSeconds").ok_or("rustWattSeconds")?;
            bt.maximum_inbound_energy_ratio = f(v, "maximumInboundEnergyRatio").unwrap_or(4.0);
            bt.rechargable = b(v, "rechargable").unwrap_or(false);
            bt.charge_ratio = f(v, "chargeRatio").unwrap_or(0.25);
            bt.active_drain = i(v, "activeDrain").unwrap_or(0);
            bt.last_charge_in = f(v, "lastChargeIn").unwrap_or(0.0);
            bt.was_loaded = b(v, "wasLoaded").unwrap_or(false);
            bt.last_discharge_check = f(v, "lastDischargeCheck").unwrap_or(0.0);
            bt.input_history = list(v, "inputHistory").iter().filter_map(Value::as_i64).map(|x| x as i32).collect();
        }
        Kind::Branch { branch_amount } => *branch_amount = need_i("branchAmount")?,
        Kind::Light { consumption } if ty != "OrientableLight" => *consumption = need_i("powerConsumption")?,
        Kind::CustomDoor(c) => {
            c.target_door = v.get("targetDoor").and_then(Value::as_u64);
            c.input_open_amount = i(v, "inputOpenAmount").unwrap_or(0);
            c.input_close_amount = i(v, "inputCloseAmount").unwrap_or(0);
            c.delayed_action = i(v, "delayedAction").unwrap_or(0);
        }
        Kind::And(p) | Kind::Or(p) | Kind::Blocker(p) => {
            p.input1_amount = i(v, "input1Amount").unwrap_or(0);
            p.input2_amount = i(v, "input2Amount").unwrap_or(0);
        }
        Kind::Xor(x) => {
            x.input1_amount = i(v, "input1Amount").unwrap_or(0);
            x.input2_amount = i(v, "input2Amount").unwrap_or(0);
            x.input1_set = b(v, "input1Set").unwrap_or(false);
            x.input2_set = b(v, "input2Set").unwrap_or(false);
            x.first_run = b(v, "firstRun").unwrap_or(true);
        }
        Kind::Combiner(c) => {
            for (n, k) in ["input1Amount", "input2Amount", "input3Amount"].iter().enumerate() {
                c[n] = i(v, k).unwrap_or(0);
            }
        }
        Kind::Timer(t) => {
            t.timer_length = f(v, "timerLength").unwrap_or(t.timer_length);
            t.time_passed = f(v, "timePassed").unwrap_or(0.0);
            t.input1_amount = f(v, "input1Amount").unwrap_or(0.0);
            t.server_start_time = f(v, "serverStartTime").unwrap_or(-1.0);
        }
        Kind::DoorManipulator(d) => {
            d.target_door = v.get("targetDoor").and_then(Value::as_u64);
            d.power_action = i(v, "powerAction").unwrap_or(0);
            d.toggle = b(v, "toggle").unwrap_or(true);
        }
        Kind::Plain { .. } | Kind::Light { .. } | Kind::Switch | Kind::Splitter | Kind::Unported(_) => {}
    }
    Ok(Node {
        id,
        ty: ty.to_string(),
        kind,
        flags: i(v, "flags").unwrap_or(0),
        destroyed: b(v, "IsDestroyed").unwrap_or(false),
        io_type: i(v, "ioType").map(i64::from).and_then(IoType::from_i64).unwrap_or(IoType::Electric),
        source_item: v.get("sourceItem.itemid").is_some_and(|x| !x.is_null()),
        inputs: slots(v, IN_ID, IN_SLOT, IN_TYPE, Some(IN_MAIN), Some(IN_ROOT))?,
        outputs: slots(v, OUT_ID, OUT_SLOT, OUT_TYPE, None, None)?,
        cached_outputs_used: i(v, "cachedOutputsUsed").unwrap_or(0),
        last_passthrough_energy: i(v, "lastPassthroughEnergy").unwrap_or(-1),
        last_energy: i(v, "lastEnergy").unwrap_or(0),
        current_energy: i(v, "currentEnergy").unwrap_or(0),
        changed_count: i(v, "changedCount").unwrap_or(0),
        last_change_time: f(v, "lastChangeTime").unwrap_or(0.0),
        last_update_time: f(v, "lastUpdateTime").unwrap_or(0.0),
        last_update_blocked_frame: i(v, "lastUpdateBlockedFrame").unwrap_or(0),
        ensure_outputs_updated: b(v, "ensureOutputsUpdated").unwrap_or(false),
        invokes: Default::default(),
    })
}

fn put(m: &mut Map<String, Value>, k: &str, v: impl Into<Value>) {
    m.insert(k.to_string(), v.into());
}

fn slot_ids(s: &[Slot]) -> Value {
    Value::Array(s.iter().map(|x| Value::from(x.connected.unwrap_or(0))).collect())
}

fn slot_to(s: &[Slot]) -> Value {
    Value::Array(s.iter().map(|x| Value::from(x.connected_to_slot)).collect())
}

/// The modelled fields, as the probe writes them.
pub fn fields(n: &Node) -> Map<String, Value> {
    let mut m = Map::new();
    put(&mut m, "flags", n.flags);
    if n.ty == "Door" {
        return m;
    }
    put(&mut m, "cachedOutputsUsed", n.cached_outputs_used);
    put(&mut m, "lastPassthroughEnergy", n.last_passthrough_energy);
    put(&mut m, "lastEnergy", n.last_energy);
    put(&mut m, "currentEnergy", n.current_energy);
    put(&mut m, "changedCount", n.changed_count);
    put(&mut m, "lastChangeTime", f32_val(n.last_change_time));
    put(&mut m, "lastUpdateTime", f32_val(n.last_update_time));
    put(&mut m, "lastUpdateBlockedFrame", n.last_update_blocked_frame);
    put(&mut m, "ensureOutputsUpdated", n.ensure_outputs_updated);
    put(&mut m, IN_ID, slot_ids(&n.inputs));
    put(&mut m, IN_SLOT, slot_to(&n.inputs));
    put(&mut m, OUT_ID, slot_ids(&n.outputs));
    put(&mut m, OUT_SLOT, slot_to(&n.outputs));
    match &n.kind {
        Kind::Generator(g) => put(&mut m, "currentPowergridStage", g.current_powergrid_stage),
        Kind::Battery(bt) => {
            put(&mut m, "rustWattSeconds", f32_val(bt.rust_watt_seconds));
            put(&mut m, "activeDrain", bt.active_drain);
            put(&mut m, "lastChargeIn", f32_val(bt.last_charge_in));
            put(&mut m, "wasLoaded", bt.was_loaded);
            put(&mut m, "lastDischargeCheck", f32_val(bt.last_discharge_check));
            put(&mut m, "inputHistory", Value::Array(bt.input_history.iter().map(|&x| Value::from(x)).collect()));
        }
        Kind::Branch { branch_amount } => put(&mut m, "branchAmount", *branch_amount),
        Kind::And(p) | Kind::Or(p) | Kind::Blocker(p) => {
            put(&mut m, "input1Amount", p.input1_amount);
            put(&mut m, "input2Amount", p.input2_amount);
        }
        Kind::Xor(x) => {
            put(&mut m, "input1Amount", x.input1_amount);
            put(&mut m, "input2Amount", x.input2_amount);
            put(&mut m, "input1Set", x.input1_set);
            put(&mut m, "input2Set", x.input2_set);
            put(&mut m, "firstRun", x.first_run);
        }
        Kind::Combiner(c) => {
            put(&mut m, "input1Amount", c[0]);
            put(&mut m, "input2Amount", c[1]);
            put(&mut m, "input3Amount", c[2]);
        }
        Kind::Timer(t) => {
            put(&mut m, "timePassed", f32_val(t.time_passed));
            put(&mut m, "input1Amount", f32_val(t.input1_amount));
            put(&mut m, "serverStartTime", f32_val(t.server_start_time));
        }
        Kind::DoorManipulator(d) => {
            put(&mut m, "targetDoor", d.target_door.map(Value::from).unwrap_or(Value::Null));
            put(&mut m, "toggle", d.toggle);
        }
        Kind::CustomDoor(c) => {
            put(&mut m, "targetDoor", c.target_door.map(Value::from).unwrap_or(Value::Null));
            put(&mut m, "inputOpenAmount", c.input_open_amount);
            put(&mut m, "inputCloseAmount", c.input_close_amount);
            put(&mut m, "delayedAction", c.delayed_action);
        }
        Kind::Plain { .. } | Kind::Light { .. } | Kind::Switch | Kind::Splitter | Kind::Unported(_) => {}
    }
    m
}
