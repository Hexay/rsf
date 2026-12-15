//! `watch.jsonl` (ours' `+rsf.watch` or the tap's `RSF_WATCH`) as frames of decoded leaves.

use std::collections::BTreeMap;
use std::io::BufRead;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde_json::Value;

use super::super::tree::{ENTITY, Leaves, Schema, Val};

/// Field paths ([`Ent::leaves`]) and statics are keyed with this prefix, apart from proto leaves.
pub const FIELD: &str = "@";

pub struct Ent {
    pub pid: u32,
    pub leaves: Leaves,
}

pub struct Frame {
    pub f: i64,
    pub tt: f32,
    /// Ours' only: vanilla's `Time.time` of the frame (pins' clock), `None` while the window is held.
    pub vt: Option<f32>,
    pub ents: BTreeMap<u64, Ent>,
    pub statics: Leaves,
}

/// A dir means its `watch.jsonl`.
pub fn resolve(p: &Path) -> PathBuf {
    if p.is_dir() { p.join("watch.jsonl") } else { p.to_owned() }
}

fn hex_bits(s: &str) -> Option<Val> {
    let h = s.strip_prefix("0x")?;
    match h.len() {
        8 => u32::from_str_radix(h, 16).ok().map(Val::F32),
        16 => u64::from_str_radix(h, 16).ok().map(Val::F64),
        _ => None,
    }
}

/// A probe-format value (floats as bit strings) flattened under `path`.
pub fn flatten(path: &str, v: &Value, out: &mut Leaves) {
    match v {
        // the tap's unrecorded marker compares as the null it was before enc 3
        _ if calldiff::unrecorded(v) => _ = out.insert(path.into(), Val::Str("<null>".into())),
        Value::Null => _ = out.insert(path.into(), Val::Str("<null>".into())),
        Value::Bool(b) => _ = out.insert(path.into(), Val::Bool(*b)),
        Value::Number(n) => _ = out.insert(path.into(), n.as_i64().map_or_else(|| Val::U(n.as_u64().unwrap_or_default()), Val::I)),
        Value::String(s) => _ = out.insert(path.into(), hex_bits(s).unwrap_or_else(|| Val::Str(s.clone()))),
        Value::Array(a) => a.iter().enumerate().for_each(|(i, x)| flatten(&format!("{path}[{i}]"), x, out)),
        Value::Object(m) => m.iter().for_each(|(k, x)| flatten(&format!("{path}.{k}"), x, out)),
    }
}

fn f32_of(r: &Value, k: &str) -> Option<f32> {
    r[k].as_str().and_then(hex_bits).and_then(|v| match v {
        Val::F32(b) => Some(f32::from_bits(b)),
        _ => None,
    })
}

fn record(schema: &Schema, r: &Value, frame: &mut Frame) -> Result<(), String> {
    if let Some(s) = r["statics"].as_object() {
        s.iter().for_each(|(k, v)| flatten(&format!("{FIELD}{k}"), v, &mut frame.statics));
        return Ok(());
    }
    let id = r["ent"].as_u64().ok_or("record without ent")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(r["save"].as_str().unwrap_or_default()).map_err(|e| format!("ent {id}: {e}"))?;
    let mut leaves = schema.leaves(ENTITY, &bytes).map_err(|e| format!("ent {id}: {e}"))?;
    if let Some(v) = r["v"].as_object() {
        v.iter().for_each(|(k, x)| flatten(&format!("{FIELD}{k}"), x, &mut leaves));
    }
    frame.ents.insert(id, Ent { pid: r["pid"].as_u64().unwrap_or_default() as u32, leaves });
    Ok(())
}

/// Records of one frame are consecutive; frames come in file order.
pub fn load(path: &Path, schema: &Schema) -> Result<Vec<Frame>, String> {
    let path = resolve(path);
    let file = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    read(std::io::BufReader::new(file), schema).map_err(|e| format!("{}{e}", path.display()))
}

pub fn read(r: impl BufRead, schema: &Schema) -> Result<Vec<Frame>, String> {
    let mut out: Vec<Frame> = Vec::new();
    for (n, line) in r.lines().enumerate() {
        let line = line.map_err(|e| format!(": {e}"))?;
        if line.trim().is_empty() {
            continue;
        }
        let r: Value = serde_json::from_str(&line).map_err(|e| format!(":{}: {e}", n + 1))?;
        let f = r["f"].as_i64().ok_or_else(|| format!(":{}: no f", n + 1))?;
        match out.last_mut() {
            Some(l) if l.f == f => record(schema, &r, l),
            _ => {
                let (tt, vt) = (f32_of(&r, "tt").unwrap_or(f32::NAN), f32_of(&r, "vt"));
                let mut fr = Frame { f, tt, vt, ents: BTreeMap::new(), statics: Leaves::new() };
                let done = record(schema, &r, &mut fr);
                out.push(fr);
                done
            }
        }
        .map_err(|e| format!(":{}: {e}", n + 1))?;
    }
    Ok(out)
}
