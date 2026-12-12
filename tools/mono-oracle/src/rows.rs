//! Vanilla's recorded outputs, as (input words, output words): the live-server oracle rows
//! (`data/oracle/*.jsonl`, docs/truth/TRUTH-EXTRACTOR.md § Oracle) and MathOracle's
//! `crates/rsf-unity/src/unity_math_cal.json`.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::OnceLock;

use serde_json::Value;

pub enum Rows {
    None,
    /// `data/oracle/<name>.jsonl`.
    Oracle(&'static str),
    /// A MathOracle op whose first N words are inputs.
    Cal(&'static str, usize),
    /// A MathOracle BallistaGun op: `[gun, args…, out]`, the gun's `gun_clamps` pair at this offset prepended.
    Gun(&'static str, usize),
}

pub type Row = (Vec<u32>, Vec<u32>);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn word(v: &Value) -> Option<u32> {
    match v {
        Value::String(s) => u32::from_str_radix(s, 16).ok(),
        Value::Number(n) => n.as_i64().map(|i| i as u32),
        Value::Bool(b) => Some(u32::from(*b)),
        _ => None,
    }
}

fn words(v: &Value) -> Option<Vec<u32>> {
    v.as_array()?.iter().map(word).collect()
}

fn oracle(name: &str) -> Result<Vec<Row>, String> {
    let path = root().join(format!("data/oracle/{name}.jsonl"));
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut rows = Vec::new();
    for line in text.lines() {
        let v: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        if let (Some(i), Some(o)) = (v.get("in").and_then(words), v.get("out").and_then(words)) {
            rows.push((i, o));
        }
    }
    Ok(rows)
}

fn cal() -> Result<&'static BTreeMap<String, Vec<Vec<i32>>>, String> {
    static CAL: OnceLock<Result<BTreeMap<String, Vec<Vec<i32>>>, String>> = OnceLock::new();
    CAL.get_or_init(|| {
        let path = root().join("crates/rsf-unity/src/unity_math_cal.json");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        serde_json::from_value(v["ops"].clone()).map_err(|e| e.to_string())
    })
    .as_ref()
    .map_err(Clone::clone)
}

fn op(name: &str) -> Result<Vec<Vec<u32>>, String> {
    let rows = cal()?.get(name).ok_or(format!("no cal op {name}"))?;
    Ok(rows.iter().map(|r| r.iter().map(|&x| x as u32).collect()).collect())
}

pub fn load(rows: &Rows) -> Result<Vec<Row>, String> {
    match *rows {
        Rows::None => Ok(Vec::new()),
        Rows::Oracle(name) => oracle(name),
        Rows::Cal(name, k) => Ok(op(name)?.into_iter().map(|r| (r[..k].to_vec(), r[k..].to_vec())).collect()),
        Rows::Gun(name, off) => {
            let clamps: HashMap<u32, Vec<u32>> = op("gun_clamps")?.into_iter().map(|r| (r[0], r[1..].to_vec())).collect();
            op(name)?
                .into_iter()
                .map(|r| {
                    let c = clamps.get(&r[0]).ok_or(format!("{name}: no gun_clamps row for {:#x}", r[0]))?;
                    let (args, out) = r[1..].split_at(r.len() - 2);
                    Ok(([&c[off..off + 2], args].concat(), out.to_vec()))
                })
                .collect()
        }
    }
}
