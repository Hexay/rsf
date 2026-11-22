//! `ai-root-motion <gen2.json> <livestock.jsonl>`: fills each hosted `InitShared` record's
//! `RootMotionData` fields from truth gen2.json (`rootMotionRefs` + `rootMotion`, tools/truth
//! `Gen2RootMotion.cs`), keyed as a probe of those paths would record them:
//! `<field>.inPlaceAnimation.name`, `<field>.inPlaceAnimation.length` (f32 hex) and
//! `<field>.<x|y|z>MotionCurve.length` / `<field>.yRotationCurve.length` (key counts). Derived
//! values only: the curve keys stay in out/truth. Rewrites the file; lines it doesn't touch stay
//! byte-identical.

use std::collections::HashMap;

use rsf_ai::prefab::HOSTED_INIT;
use serde_json::{Map, Value};

const CURVES: [&str; 4] = ["xMotionCurve", "yMotionCurve", "zMotionCurve", "yRotationCurve"];
const SHORT_NAME: &str = "this.baseEntity.ShortPrefabName";

fn hex(f: f64) -> Value {
    Value::String(format!("0x{:08x}", (f as f32).to_bits()))
}

/// The derived keys of one `RootMotionData` at `field`.
fn keys(field: &str, rm: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    let clip = rm.get("inPlaceAnimation").filter(|c| !c.is_null());
    out.insert(format!("{field}.inPlaceAnimation.name"), clip.and_then(|c| c.get("name")).cloned().unwrap_or(Value::Null));
    out.insert(format!("{field}.inPlaceAnimation.length"), clip.and_then(|c| c.get("length")?.as_f64()).map_or(Value::Null, hex));
    for c in CURVES {
        let n = rm.get(c).and_then(|c| c.get("keys")?.as_array()).map(Vec::len);
        out.insert(format!("{field}.{c}.length"), n.map_or(Value::Null, Value::from));
    }
    out
}

struct Gen2 {
    /// Lowercase file stem → (fsmType, field path → asset name).
    prefabs: HashMap<String, (String, Map<String, Value>)>,
    table: Map<String, Value>,
}

fn load(path: &str) -> Result<Gen2, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let j: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    let table = j.get("rootMotion").and_then(Value::as_object).cloned().ok_or(format!("{path}: no rootMotion (a dump before Gen2RootMotion)"))?;
    let mut prefabs = HashMap::new();
    for p in j.get("prefabs").and_then(Value::as_array).into_iter().flatten() {
        let (Some(path), Some(fsm), Some(refs)) = (p.get("path").and_then(Value::as_str), p.get("fsmType").and_then(Value::as_str), p.get("rootMotionRefs").and_then(Value::as_object)) else { continue };
        let stem = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".prefab").to_ascii_lowercase();
        prefabs.insert(stem, (fsm.to_owned(), refs.clone()));
    }
    Ok(Gen2 { prefabs, table })
}

/// `line` with its FSM nodes' root-motion keys filled; None when it isn't a hosted record.
fn fill(line: &str, g: &Gen2) -> Result<Option<String>, String> {
    let Ok(mut j) = serde_json::from_str::<Value>(line) else { return Ok(None) };
    if !j.get("fn").and_then(Value::as_str).is_some_and(|f| HOSTED_INIT.contains(&f)) {
        return Ok(None);
    }
    let short = j.pointer(&format!("/v/{}", SHORT_NAME.replace('/', "~1"))).and_then(Value::as_str).ok_or("hosted record without ShortPrefabName")?.to_owned();
    let (fsm, refs) = g.prefabs.get(&short).ok_or(format!("{short}: not in gen2.json"))?;
    let mut add = Map::new();
    for (field, name) in refs {
        let name = name.as_str().ok_or(format!("{short} {field}: bad ref"))?;
        let rm = g.table.get(name).ok_or(format!("{short} {field}: {name} not in rootMotion"))?;
        add.extend(keys(field, rm));
    }
    for snap in ["pre", "post"] {
        for n in j.get_mut(snap).and_then(|s| s.get_mut("nodes")).and_then(Value::as_array_mut).into_iter().flatten() {
            if n.get("type").and_then(Value::as_str) != Some(fsm) {
                continue;
            }
            if let Some(v) = n.get_mut("v").and_then(Value::as_object_mut) {
                // prefab_line drops nulls: a null field (no in-place clip) stays absent
                v.extend(add.iter().filter(|(_, x)| !x.is_null()).map(|(k, x)| (k.clone(), x.clone())));
            }
        }
    }
    eprintln!("{short}: {} root-motion fields", refs.len());
    serde_json::to_string(&j).map(Some).map_err(|e| e.to_string())
}

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    let (Some(gen2), Some(dst)) = (a.get(1), a.get(2)) else {
        return Err("usage: ai-root-motion <gen2.json> <livestock.jsonl>".into());
    };
    let g = load(gen2)?;
    let old = std::fs::read_to_string(dst).map_err(|e| format!("{dst}: {e}"))?;
    let mut out = String::with_capacity(old.len());
    for l in old.lines() {
        out.push_str(&fill(l, &g)?.unwrap_or_else(|| l.to_owned()));
        out.push('\n');
    }
    std::fs::write(dst, out).map_err(|e| format!("{dst}: {e}"))
}
