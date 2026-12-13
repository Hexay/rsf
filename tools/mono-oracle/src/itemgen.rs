//! `itemgen FNS.txt OUT`: seed vectors for Item / ItemContainer fns nothing captured (docs/oracle/BATCH.md
//! § Items). Seeds cover every overload whose params this can fill (ours may port any one), over a few unlike
//! definitions: `this` first, then a second Item and an ItemContainer, holding only the fields the hand
//! ports' item graph reads (rsf-server vector/item_graph.rs). No `parent`/contents links: ours doesn't
//! build them. Synth runs vanilla on each as recorded (no post to self-check: [`generated`]).

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::{Map, Value, json};

use crate::itemdefs::truth;
use crate::mono::{Mono, P};
use crate::reflect::Kind;

const SRC: &str = "itemgen#";
const THIS_ITEM: u64 = 101;
const ARG_ITEM: u64 = 102;
const CONTAINER: u64 = 201;

/// A seed this made: trusted as is.
pub fn generated(v: &rsf_vectors::Vector) -> bool {
    v.src.contains(SRC)
}

/// Unlike definitions, one per trait (the lowest itemid having it): plain stack, condition, wearable,
/// container mod, consumable, projectile, spoiling.
fn defs() -> Vec<i64> {
    let has = |d: &Value, ty: &str| d["components"].as_array().is_some_and(|c| c.iter().any(|c| c["$type"] == ty));
    let picks: [&dyn Fn(&Value) -> bool; 7] = [
        &|d| d["stackable"].as_i64().unwrap_or(1) > 1 && d["components"].as_array().is_none_or(Vec::is_empty),
        &|d| d["condition"]["enabled"].as_bool() == Some(true),
        &|d| has(d, "ItemModWearable"),
        &|d| has(d, "ItemModContainer"),
        &|d| has(d, "ItemModConsumable"),
        &|d| has(d, "ItemModProjectile"),
        &|d| has(d, "ItemModFoodSpoiling"),
    ];
    let mut ids: Vec<&i64> = truth().keys().collect();
    ids.sort_unstable();
    let picked: BTreeSet<i64> = picks.iter().filter_map(|p| ids.iter().find(|id| p(&truth()[**id])).map(|id| **id)).collect();
    picked.into_iter().collect()
}

fn item(uid: u64, itemid: i64) -> Value {
    let max = truth()[&itemid]["condition"]["max"].as_f64().filter(|_| truth()[&itemid]["condition"]["enabled"] == true).unwrap_or(0.0);
    let bits = Value::from(format!("0x{:08x}", (max as f32).to_bits()));
    json!({"id": null, "type": "Item", "v": {
        "uid": uid, "info": itemid, "amount": 1, "position": 0, "flags": 0, "dirty": false, "isServer": true,
        "_condition": bits, "_maxCondition": bits,
    }})
}

fn container() -> Value {
    json!({"id": null, "type": "ItemContainer", "v": {
        "uid": CONTAINER, "capacity": 6, "flags": 0, "allowedContents": 1, "maxStackSize": 0, "dirty": false,
        "isServer": true, "temperature": "0x41700000", "containerVolume": 0,
    }})
}

/// A param's value, or None when this can't build one.
fn arg(m: &Mono, ty: P, itemid: i64) -> Option<Value> {
    Some(match m.kind(ty) {
        Kind::Bool => json!(true),
        Kind::Int(..) => json!(1),
        Kind::R4 => json!("0x3f800000"),
        Kind::R8 => json!("0x3ff0000000000000"),
        Kind::Str => json!("x"),
        Kind::Struct(k) => match m.class_name(k).as_str() {
            "Vector3" => json!(["0x00000000", "0x00000000", "0x00000000"]),
            _ => return None,
        },
        Kind::Ref(k) => match m.class_name(k).as_str() {
            "Item" => json!({"item": ARG_ITEM}),
            "ItemContainer" => json!({"container": CONTAINER}),
            "ItemDefinition" => json!({"itemid": itemid}),
            _ => Value::Null,
        },
        Kind::Other(_) => return None,
    })
}

/// `f`'s seeds, or why none.
fn seeds(m: &Mono, f: &str) -> Result<Vec<Value>, String> {
    let (ty, name) = f.rsplit_once('.').ok_or("no type")?;
    let k = m.find_class(ty).ok_or_else(|| format!("no class {ty}"))?;
    let ids = defs();
    let overloads: Vec<P> =
        m.methods_named(k, name).into_iter().filter(|&c| m.param_types(c).iter().all(|t| !m.is_byref(*t) && arg(m, *t, ids[0]).is_some())).collect();
    if overloads.is_empty() {
        return Err("no overload with buildable params".into());
    }
    Ok(overloads.iter().enumerate().flat_map(|(o, &method)| seeds_of(m, f, ty, method, &ids, o)).collect())
}

/// One overload's seeds, one per definition (src `itemgen#<overload>.<def>`).
fn seeds_of(m: &Mono, f: &str, ty: &str, method: P, ids: &[i64], o: usize) -> Vec<Value> {
    let (names, types) = (m.param_names(method), m.param_types(method));
    ids.iter()
        .enumerate()
        .map(|(i, &id)| {
            let args: Map<String, Value> = names.iter().zip(&types).map(|(n, t)| (n.clone(), arg(m, *t, id).unwrap_or(Value::Null))).collect();
            let mut nodes = vec![item(THIS_ITEM, id), item(ARG_ITEM, id), container()];
            if ty == "ItemContainer" {
                nodes.rotate_right(1);
            }
            // a placeholder `ret` so synth keeps vanilla's (vfuzz.rs `synth`); a void fn's stays absent
            json!({"fn": f, "ent": null, "args": args, "ret": 0, "pre": {"nodes": nodes, "s": {}}, "post": {"nodes": [], "s": {}},
                   "calls": [], "src": format!("{SRC}{o}.{i}")})
        })
        .collect()
}

pub fn run(m: &Mono, args: Vec<String>) -> Result<bool, String> {
    let [fns, out] = args.as_slice() else { return Err("itemgen FNS.txt OUT".into()) };
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    if truth().is_empty() {
        return Err("no truth items (crate::itemdefs)".into());
    }
    let list = std::fs::read_to_string(fns).map_err(|e| format!("{fns}: {e}"))?;
    let (mut made, mut none) = (0, Vec::new());
    for f in list.split_whitespace().filter(|f| f.starts_with("Item.") || f.starts_with("ItemContainer.")) {
        match seeds(m, f) {
            Ok(vs) => {
                let text: String = vs.iter().map(|v| format!("{v}\n")).collect();
                std::fs::write(out.join(format!("{f}.jsonl")), text).map_err(|e| format!("{f}: {e}"))?;
                made += 1;
            }
            Err(e) => none.push(format!("{f}: {e}")),
        }
    }
    none.iter().for_each(|n| eprintln!("itemgen: {n}"));
    println!("itemgen: {made} fns seeded, {} not", none.len());
    Ok(true)
}
