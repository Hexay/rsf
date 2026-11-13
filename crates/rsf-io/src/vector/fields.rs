//! Node state ↔ vanilla's field names and probe encodings (ints, bools, floats as bits).

use serde_json::{Map, Value};

use super::classes;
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
pub const IN_HANDLE: &str = "inputs.*.handlePosition";
pub const OUT_HANDLE: &str = "outputs.*.handlePosition";

/// A list of `Vector3`/`Quaternion` float bit strings.
pub(super) fn floats<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let x: Vec<f32> = v.as_array()?.iter().filter_map(f32_of).collect();
    <[f32; N]>::try_from(x).ok()
}

pub(super) fn i(v: &Map<String, Value>, k: &str) -> Option<i32> {
    v.get(k)?.as_i64().map(|x| x as i32)
}

pub(super) fn f(v: &Map<String, Value>, k: &str) -> Option<f32> {
    f32_of(v.get(k)?)
}

pub(super) fn b(v: &Map<String, Value>, k: &str) -> Option<bool> {
    v.get(k)?.as_bool()
}

pub(super) fn list<'a>(v: &'a Map<String, Value>, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

pub(super) fn put(m: &mut Map<String, Value>, k: &str, v: impl Into<Value>) {
    m.insert(k.to_string(), v.into());
}

fn slots(v: &Map<String, Value>, ids: &str, to: &str, ty: &str, main: Option<&str>, root: Option<&str>, handle: &str) -> Result<Vec<Slot>, String> {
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
                handle: floats(&at(Some(handle), n)).unwrap_or_default(),
            })
        })
        .collect()
}

/// A node from its probe fields; `kind` is the class default, overwritten by what `v` holds.
pub fn node(id: u64, ty: &str, mut kind: Kind, v: &Map<String, Value>) -> Result<Node, String> {
    classes::read(&mut kind, ty, v)?;
    Ok(Node {
        id,
        ty: ty.to_string(),
        kind,
        flags: i(v, "flags").unwrap_or(0),
        destroyed: b(v, "IsDestroyed").unwrap_or(false),
        io_type: i(v, "ioType").map(i64::from).and_then(IoType::from_i64).unwrap_or(IoType::Electric),
        source_item: v.get("sourceItem.itemid").is_some_and(|x| !x.is_null()),
        inputs: slots(v, IN_ID, IN_SLOT, IN_TYPE, Some(IN_MAIN), Some(IN_ROOT), IN_HANDLE)?,
        outputs: slots(v, OUT_ID, OUT_SLOT, OUT_TYPE, None, None, OUT_HANDLE)?,
        pos: v.get("transform.position").and_then(floats).unwrap_or_default(),
        rot: v.get("transform.rotation").and_then(floats).unwrap_or([0.0, 0.0, 0.0, 1.0]),
        cached_outputs_used: i(v, "cachedOutputsUsed").unwrap_or(0),
        last_passthrough_energy: i(v, "lastPassthroughEnergy").unwrap_or(-1),
        last_energy: i(v, "lastEnergy").unwrap_or(0),
        current_energy: i(v, "currentEnergy").unwrap_or(0),
        changed_count: i(v, "changedCount").unwrap_or(0),
        last_change_time: f(v, "lastChangeTime").unwrap_or(0.0),
        last_update_time: f(v, "lastUpdateTime").unwrap_or(0.0),
        last_update_blocked_frame: i(v, "lastUpdateBlockedFrame").unwrap_or(0),
        ensure_outputs_updated: b(v, "ensureOutputsUpdated").unwrap_or(false),
    })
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
    classes::write(&n.kind, &mut m);
    m
}
