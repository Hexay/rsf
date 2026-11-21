//! `replay watch`: one line per watch.jsonl record (docs/net/replay/STATEDIFF.md § Watch), its `save` decoded
//! through the schema. Default: the `v` fields and statics only; `--field` also matches save
//! leaves (`baseEntity.pos`), `--all` prints every leaf.

use std::io::{BufRead, Write};
use std::path::Path;

use base64::Engine as _;
use serde_json::Value;

use super::{Filter, list, resolve, show};
use crate::regress::flag;
use crate::statediff::tree::{DEFAULT_SCHEMA, ENTITY, Schema};

pub fn run(p: &Path, flags: &[(String, String)], f: &Filter, out: &mut impl Write) -> Result<(), String> {
    let path = resolve(p, "watch.jsonl");
    let file = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let all = flag(flags, "all").is_some();
    let statics = list(flag(flags, "static"));
    let schema = (all || !f.fields.is_empty()).then(|| Schema::load(Path::new(flag(flags, "schema").unwrap_or(DEFAULT_SCHEMA)))).transpose()?;
    let (mut shown, mut matched) = (0usize, 0usize);
    for line in std::io::BufReader::new(file).lines() {
        let line = line.map_err(|e| format!("{}: {e}", path.display()))?;
        let Ok(r) = serde_json::from_str::<Value>(&line) else { continue };
        let fr = r["f"].as_i64().unwrap_or_default();
        let tt = r["tt"].as_str().and_then(super::hex_float).and_then(|s| s.parse::<f64>().ok()).unwrap_or(f64::NAN);
        if !(f.frames.0..=f.frames.1).contains(&fr) || !(f.t.0..=f.t.1).contains(&tt) {
            continue;
        }
        let Some(body) = record(&r, f, &statics, all, schema.as_ref())? else { continue };
        matched += 1;
        if shown < f.max {
            shown += 1;
            let vt = r.get("vt").map(|v| format!(" vt={}", show(v, false))).unwrap_or_default();
            writeln!(out, "f={fr} tt={tt}{vt}{body}").map_err(|e| e.to_string())?;
        }
    }
    if matched > shown {
        writeln!(out, "… {} more", matched - shown).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The record's printed part, `None` when the filters leave nothing of it.
pub fn record(r: &Value, f: &Filter, statics: &[String], all: bool, schema: Option<&Schema>) -> Result<Option<String>, String> {
    let mut s = String::new();
    if let Some(st) = r["statics"].as_object() {
        if !f.ents.is_empty() {
            return Ok(None);
        }
        for (k, v) in st.iter().filter(|(k, _)| statics.is_empty() || statics.iter().any(|x| k.contains(x.as_str()))) {
            s += &format!(" {k}={}", show(v, f.bits));
        }
        return Ok((!s.is_empty()).then(|| format!(" statics{s}")));
    }
    let id = r["ent"].as_u64();
    if !f.ent(id) || (!statics.is_empty() && f.ents.is_empty()) {
        return Ok(None);
    }
    if let Some(v) = r["v"].as_object() {
        for (k, x) in v.iter().filter(|(k, _)| f.field(k)) {
            s += &format!(" @{k}={}", show(x, f.bits));
        }
    }
    if let Some(schema) = schema {
        let bytes = base64::engine::general_purpose::STANDARD.decode(r["save"].as_str().unwrap_or_default()).map_err(|e| format!("ent {id:?}: {e}"))?;
        let leaves = schema.leaves(ENTITY, &bytes).map_err(|e| format!("ent {id:?}: {e}"))?;
        for (k, v) in leaves.iter().filter(|(k, _)| all || f.field(k)) {
            s += &format!(" {k}={}", if f.bits { v.show() } else { v.show().split(" (0x").next().unwrap_or_default().to_owned() });
        }
    }
    if s.is_empty() && !f.fields.is_empty() {
        return Ok(None);
    }
    Ok(Some(format!(" ent={} pid={}{s}", id.map_or("?".into(), |i| i.to_string()), r["pid"])))
}
