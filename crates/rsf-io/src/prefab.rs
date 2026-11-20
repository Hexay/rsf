//! Nodes from a prefab's serialized fields (truth `entities.json`: floats as JSON numbers, enums
//! as names), through the vector field reader so both paths share one class mapping.

use serde_json::{Map, Value};

use crate::graph::{IoType, Node};
use crate::kind::{Kind, of_type};
use crate::vector::fields::{IN_HANDLE, IN_ID, IN_MAIN, IN_ROOT, IN_SLOT, IN_TYPE, OUT_HANDLE, OUT_ID, OUT_SLOT, OUT_TYPE, node};
use rsf_vectors::format::f32_val;

/// `DoorManipulator.DoorEffect` by value.
pub const DOOR_EFFECT: [&str; 3] = ["Close", "Open", "Toggle"];

fn io_type(v: &Value) -> Value {
    let n = match v.as_str() {
        Some("Electric") => 0,
        Some("Fluidic") => 1,
        Some("Kinetic") => 2,
        Some("Generic") => 3,
        Some("Industrial") => 4,
        _ => return v.clone(),
    };
    Value::from(n)
}

fn probe_value(v: &Value) -> Value {
    match v {
        Value::Number(n) if n.is_f64() => f32_val(n.as_f64().unwrap_or(0.0) as f32),
        _ => v.clone(),
    }
}

/// A `Door` as a door manipulator sees it: flags only, no slots (the vectors' form).
pub fn door_node(id: u64, flags: i32) -> Node {
    Node {
        id,
        ty: "Door".into(),
        kind: Kind::Plain { consumption: 0 },
        flags,
        destroyed: false,
        io_type: IoType::Electric,
        source_item: false,
        inputs: Vec::new(),
        outputs: Vec::new(),
        cached_outputs_used: 0,
        last_passthrough_energy: 0,
        last_energy: 0,
        current_energy: 0,
        changed_count: 0,
        last_change_time: 0.0,
        last_update_time: 0.0,
        last_update_blocked_frame: 0,
        ensure_outputs_updated: false,
        pos: [0.0; 3],
        rot: [0.0, 0.0, 0.0, 1.0],
    }
}

/// [`node_of_prefab`] for a truth `typeChain`: the node of the class it runs
/// ([`crate::kind::ported_class`]; `Node::ty` names that class).
pub fn node_of_chain<S: AsRef<str>>(id: u64, chain: &[S], fields: &Map<String, Value>) -> Option<Node> {
    node_of_prefab(id, crate::kind::ported_class(chain)?, fields)
}

/// `typeName`'s node for net id `id`, unwired, `None` for a class whose logic isn't ported.
pub fn node_of_prefab(id: u64, ty: &str, fields: &Map<String, Value>) -> Option<Node> {
    let kind = of_type(ty)?;
    let mut m: Map<String, Value> = fields.iter().map(|(k, v)| (k.clone(), probe_value(v))).collect();
    if let Some(t) = fields.get("ioType") {
        m.insert("ioType".into(), io_type(t));
    }
    // the other enums the class readers take as ints (DoorEffect, PowergridDisabledOption)
    for (key, names) in [("powerAction", &DOOR_EFFECT[..]),("ifPowergridDisabled", &["PoweredOff", "UseElectricAmount"][..])] {
        if let Some(n) = fields.get(key).and_then(Value::as_str).and_then(|s| names.iter().position(|x| *x == s)) {
            m.insert(key.into(), Value::from(n));
        }
    }
    // truth names the item ("item:fogmachine"), the class readers take the vectors' `sourceItem.itemid`
    if let Some(item) = fields.get("sourceItem").filter(|v| v.is_string()) {
        m.insert("sourceItem.itemid".into(), item.clone());
    }
    // an asset truth inlines (`$type`; e.g. collectionRates): its fields as the vectors' `field.key` paths
    for (k, o) in fields.iter().filter_map(|(k, v)| Some((k, v.as_object().filter(|o| o.contains_key("$type"))?))) {
        for (sub, v) in o.iter().filter(|(s, _)| !s.starts_with('$')) {
            m.insert(format!("{k}.{sub}"), probe_value(v));
        }
    }
    if let Some(item) = fields.get("itemToCreate").and_then(Value::as_str).and_then(|s| s.strip_prefix("item:")) {
        m.insert("itemToCreate.shortname".into(), Value::from(item));
    }
    let slots = |key: &str| fields.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    let col = |s: &[Value], f: &dyn Fn(&Value) -> Value| Value::Array(s.iter().map(f).collect());
    let (ins, outs) = (slots("inputs"), slots("outputs"));
    let zero = |_: &Value| Value::from(0);
    let get = |k: &'static str| move |s: &Value| s.get(k).cloned().unwrap_or(Value::Null);
    m.insert(IN_ID.into(), col(&ins, &zero));
    m.insert(IN_SLOT.into(), col(&ins, &zero));
    m.insert(IN_TYPE.into(), col(&ins, &|s| io_type(&get("type")(s))));
    m.insert(IN_MAIN.into(), col(&ins, &get("mainPowerSlot")));
    m.insert(IN_ROOT.into(), col(&ins, &get("rootConnectionsOnly")));
    m.insert(OUT_ID.into(), col(&outs, &zero));
    m.insert(OUT_SLOT.into(), col(&outs, &zero));
    m.insert(OUT_TYPE.into(), col(&outs, &|s| io_type(&get("type")(s))));
    let handle = |s: &Value| {
        let h = get("handlePosition")(s);
        Value::Array(["x", "y", "z"].iter().map(|k| f32_val(h.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32)).collect())
    };
    m.insert(IN_HANDLE.into(), col(&ins, &handle));
    m.insert(OUT_HANDLE.into(), col(&outs, &handle));
    // ItemDefinition fields: truth's "item:<shortname>" → the vectors' shortname paths
    let short = |v: &Value| v.as_str().and_then(|s| s.strip_prefix("item:")).map(|s| Value::from(s.to_string()));
    if let Some(items) = fields.get("ValidItems").and_then(Value::as_array) {
        m.insert("ValidItems.*.shortname".into(), Value::Array(items.iter().filter_map(short).collect()));
    }
    for k in ["defaultLiquid", "itemToCreate", "onlyAllowedItem", "freshWater"] {
        if let Some(s) = fields.get(k).and_then(short) {
            m.insert(format!("{k}.shortname"), s);
        }
    }
    // a fresh entity: no `lastPassthroughEnergy` yet (vanilla's field initializer)
    m.remove("lastPassthroughEnergy");
    node(id, ty, kind, &m).ok()
}
