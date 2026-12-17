//! ItemDefinitions for item inputs (docs/net/PROBES.md § Vectors, items): an Item node's `info` and an
//! `{"itemid": n}` arg name one by itemid, built here from out/truth/<build>/items.json (the install's
//! item prefab: its fields and ItemMod components), once per graph before any field is set (decode
//! can't build: it runs inside `Graph::set`). Left unset: object refs (prefabs, sounds, sprites,
//! `Parent`, `heldEntity`) and any field this can't encode; `ModInit`/`Initialize` don't run.

use std::collections::HashMap;
use std::sync::OnceLock;

use rsf_vectors::Vector;
use serde_json::Value;

use crate::graph::{Graph, field_addr};
use crate::mono::{Class, Mono, P};
use crate::reflect::Kind;

const ITEMS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947/items.json");

/// itemid → its truth object (empty when the truth file is missing: every `info` stays unmodelled).
pub fn truth() -> &'static HashMap<i64, Value> {
    static T: OnceLock<HashMap<i64, Value>> = OnceLock::new();
    T.get_or_init(|| {
        let Ok(s) = std::fs::read_to_string(ITEMS) else { return HashMap::new() };
        let Ok(Value::Array(a)) = serde_json::from_str::<Value>(&s) else { return HashMap::new() };
        a.into_iter().filter_map(|d| Some((d.get("itemid")?.as_i64()?, d))).collect()
    })
}

/// Every itemid `v` names: Item nodes' `info`, `{"itemid": n}` args.
pub fn named(v: &Vector) -> Vec<i64> {
    let nodes = v.pre.nodes.iter().filter(|n| n.ty == "Item").filter_map(|n| n.v.get("info")?.as_i64());
    let args = v.args.values().filter_map(|a| a.get("itemid")?.as_i64());
    let refs = v.pre.nodes.iter().flat_map(|n| n.v.iter()).filter(|(p, _)| p.ends_with(".itemid")).filter_map(|(_, x)| x.as_i64());
    let mut ids: Vec<i64> = nodes.chain(args).chain(refs).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Definitions an Item node recorded without `info` can have: its `_maxCondition` is the definition's
/// condition max (0: no condition) and its `amount` fits `stackable`. Spread over the itemid order.
fn candidates(n: &rsf_vectors::format::Node, cap: usize) -> Vec<i64> {
    let f32_of = |v: &Value| v.as_str().and_then(|s| u32::from_str_radix(s.trim_start_matches("0x"), 16).ok()).map(f32::from_bits);
    let max = n.v.get("_maxCondition").and_then(f32_of);
    let amount = n.v.get("amount").and_then(Value::as_i64).unwrap_or(1);
    let mut ids: Vec<i64> = truth()
        .iter()
        .filter(|(_, d)| d.get("stackable").and_then(Value::as_i64).unwrap_or(1) >= amount)
        .filter(|(_, d)| {
            let c = d.get("condition");
            let on = c.and_then(|c| c.get("enabled")).and_then(Value::as_bool).unwrap_or(false);
            let cmax = c.and_then(|c| c.get("max")).and_then(Value::as_f64).unwrap_or(0.0) as f32;
            match max {
                Some(m) if m > 0.0 => on && cmax == m,
                Some(_) => !on,
                None => true,
            }
        })
        .map(|(id, _)| *id)
        .collect();
    ids.sort_unstable();
    let step = ids.len().div_ceil(cap.max(1)).max(1);
    ids.into_iter().step_by(step).take(cap).collect()
}

/// `seed` itself when every Item node records `info`, else up to `cap` copies with candidate itemids
/// (`src` suffix `@i<itemid>`): synth trusts one when vanilla's replay matches the recorded post.
pub fn variants(seed: &Vector, cap: usize) -> Vec<Vector> {
    let missing: Vec<usize> = seed.pre.nodes.iter().enumerate().filter(|(_, n)| n.ty == "Item" && !n.v.contains_key("info")).map(|(i, _)| i).collect();
    if missing.is_empty() || truth().is_empty() {
        return vec![seed.clone()];
    }
    let per: Vec<Vec<i64>> = missing.iter().map(|&i| candidates(&seed.pre.nodes[i], cap)).collect();
    let n = per.iter().map(Vec::len).max().unwrap_or(0);
    (0..n)
        .map(|k| {
            let mut w = seed.clone();
            for (&i, c) in missing.iter().zip(&per) {
                if let Some(id) = c.get(k % c.len().max(1)) {
                    w.pre.nodes[i].v.insert("info".into(), Value::from(*id));
                }
            }
            w.src = format!("{}@i{}", seed.src, per[0].get(k % per[0].len().max(1)).copied().unwrap_or(0));
            w
        })
        .collect()
}

/// The ItemDefinition for `itemid`, its fields and `itemMods` from truth.
pub fn build(g: &mut Graph, itemid: i64) -> Result<P, String> {
    let t = truth().get(&itemid).ok_or_else(|| format!("itemid {itemid} not in {ITEMS}"))?;
    let m = g.m;
    let k = m.find_class("ItemDefinition").ok_or("no class ItemDefinition")?;
    let def = object(m, k)?;
    fill(g, def, k, t, "");
    let mk = m.find_class("ItemMod").ok_or("no class ItemMod")?;
    // components also list non-mods (ItemFootstepSounds): in an ItemMod[] a virtual call on one jumps wild
    let mods: Vec<P> = t.get("components").and_then(Value::as_array).into_iter().flatten().filter_map(|c| {
        let ck = m.find_class(c.get("$type")?.as_str()?).filter(|ck| m.is_subclass(*ck, mk))?;
        let o = object(m, ck).ok()?;
        fill(g, o, ck, c, "");
        Some(o)
    }).collect();
    let f = m.field(k, "itemMods").ok_or("ItemDefinition has no itemMods")?;
    let arr = m.new_array(mk, mods.len());
    for (i, o) in mods.iter().enumerate() {
        // SAFETY: arr is an ItemMod[] of mods.len() elements.
        let at = unsafe { (m.api.mono_array_addr_with_size)(arr, size_of::<P>() as i32, i) };
        m.store_ref(arr, at.cast(), *o);
    }
    m.store_ref(def, field_addr(def, f.offset), arr);
    Ok(def)
}

fn object(m: &Mono, k: Class) -> Result<P, String> {
    let o = m.instance(k, false)?;
    crate::engine::adopt(m, o);
    m.pin(o);
    Ok(o)
}

/// Sets `t`'s fields on `root` under `prefix` (a nested data object recurses: `condition.max`).
fn fill(g: &mut Graph, root: P, k: Class, t: &Value, prefix: &str) {
    let m = g.m;
    for (key, v) in t.as_object().into_iter().flatten() {
        if key.starts_with('$') || key == "components" {
            continue;
        }
        let Some(f) = m.field(k, key).filter(|f| !f.is_static) else { continue };
        let path = format!("{prefix}{key}");
        if let Some(enc) = encode(m, f.ty, v) {
            let _ = g.set(root, &path, &enc);
        } else if let (Kind::Ref(sk) | Kind::Struct(sk), Value::Object(o)) = (m.kind(f.ty), v)
            && !o.contains_key("$prefab")
            && !o.contains_key("$type")
        {
            fill(g, root, sk, v, &format!("{path}."));
        }
    }
}

/// Truth's JSON (plain floats, enum names, `{x,y,z}`) in the oracle's encoding for a field of `ty`.
fn encode(m: &Mono, ty: P, v: &Value) -> Option<Value> {
    let hex = |f: f64| Value::from(format!("0x{:08x}", (f as f32).to_bits()));
    match m.kind(ty) {
        Kind::Bool => v.as_bool().map(Value::from),
        Kind::Int(..) => v.as_i64().or_else(|| {
            let s = v.as_str()?;
            s.parse().ok().or_else(|| m.enum_value(m.class_of_type(ty), s))
        }).map(Value::from),
        Kind::R4 => v.as_f64().map(hex),
        Kind::R8 => v.as_f64().map(|f| Value::from(format!("0x{:016x}", f.to_bits()))),
        Kind::Str => v.as_str().map(Value::from),
        Kind::Struct(_) => {
            let o = v.as_object()?;
            let xs: Vec<Value> = ["x", "y", "z", "w"].iter().map_while(|c| o.get(*c)?.as_f64()).map(hex).collect();
            (xs.len() >= 2 && xs.len() == o.len()).then_some(Value::Array(xs))
        }
        _ => None,
    }
}
