//! `ai-gen2-fill <gen2.json> <livestock.jsonl | prefabs.jsonl>`: fills each hosted `InitShared`
//! record's FSM node, and each `RustNavMeshAgent.Tick` record's agent node (by its class), from
//! truth gen2.json (tools/truth `Gen2Dump.cs`), keyed as a probe of those paths would record them.
//! Derived values only: curve keys stay in out/truth. Rewrites the file; lines it doesn't touch
//! stay byte-identical.
//! - The agent's serialized `desiredSwimDepth`: `desiredSwimDepth.DefaultValue` (f32 hex; hosted
//!   records under `baseEntity.RestingAgent.`), which probes don't record.
//! - `RootMotionData` fields (`rootMotionRefs` + `rootMotion`): `<field>.inPlaceAnimation.name`,
//!   `<field>.inPlaceAnimation.length` (f32 hex), `<field>.<x|y|z>MotionCurve.length` /
//!   `<field>.yRotationCurve.length` (key counts).
//! - The prefab's `SenseComponent.team` (`teams`): `Senses.team.name`, `.players`, `.attackers`
//!   (NPCStance values), `.attacks.*.name`, `.fears.*.name`, as `life::facts::at_tick` reads them.

use std::collections::HashMap;

use rsf_ai::prefab::HOSTED_INIT;
use serde_json::{Map, Value};

const CURVES: [&str; 4] = ["xMotionCurve", "yMotionCurve", "zMotionCurve", "yRotationCurve"];
const SHORT_NAME: &str = "this.baseEntity.ShortPrefabName";
const TEAM_REF: &str = "NPCTeam:";

fn hex(f: f64) -> Value {
    Value::String(format!("0x{:08x}", (f as f32).to_bits()))
}

/// The derived keys of one `RootMotionData` at `field`.
fn root_motion_keys(field: &str, rm: &Value) -> Map<String, Value> {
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

/// `NPCStance` by name (Ser writes enums by name).
fn stance(v: Option<&Value>) -> Result<Value, String> {
    match v.and_then(Value::as_str) {
        Some("Ignore") => Ok(0.into()),
        Some("Attack") => Ok(1.into()),
        Some("Fear") => Ok(2.into()),
        s => Err(format!("NPCStance {s:?}")),
    }
}

fn team_names(v: Option<&Value>) -> Value {
    let refs = v.and_then(Value::as_array).into_iter().flatten();
    refs.filter_map(|r| Some(Value::String(r.as_str()?.strip_prefix(TEAM_REF)?.to_owned()))).collect()
}

/// `Senses.team.*` of the team named `name`.
fn team_keys(name: &str, teams: &Map<String, Value>) -> Result<Map<String, Value>, String> {
    let t = teams.get(name).ok_or(format!("team {name} not in gen2.json teams"))?;
    let mut out = Map::new();
    out.insert("Senses.team.name".into(), name.into());
    out.insert("Senses.team.players".into(), stance(t.get("players"))?);
    out.insert("Senses.team.attackers".into(), stance(t.get("attackers"))?);
    out.insert("Senses.team.attacks.*.name".into(), team_names(t.get("attacks")));
    out.insert("Senses.team.fears.*.name".into(), team_names(t.get("fears")));
    Ok(out)
}

struct Gen2Prefab {
    fsm: String,
    /// Field path → RootMotionData name.
    refs: Map<String, Value>,
    team: Option<String>,
    /// `RustNavMeshAgent.desiredSwimDepth.defaultValue`.
    swim_depth: Option<f64>,
}

const AGENT_TICK: &str = "Rust.Ai.Gen2.RustNavMeshAgent.Tick";
const SWIM_DEPTH: &str = "desiredSwimDepth.DefaultValue";

struct Gen2 {
    /// By lowercase file stem.
    prefabs: HashMap<String, Gen2Prefab>,
    root_motion: Map<String, Value>,
    teams: Map<String, Value>,
}

fn load(path: &str) -> Result<Gen2, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let j: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    let table = |k: &str| j.get(k).and_then(Value::as_object).cloned().ok_or(format!("{path}: no {k} (an older Gen2Dump)"));
    let (root_motion, teams) = (table("rootMotion")?, table("teams")?);
    let mut prefabs = HashMap::new();
    for p in j.get("prefabs").and_then(Value::as_array).into_iter().flatten() {
        let (Some(path), Some(fsm), Some(refs)) = (p.get("path").and_then(Value::as_str), p.get("fsmType").and_then(Value::as_str), p.get("rootMotionRefs").and_then(Value::as_object)) else { continue };
        let team = p.pointer("/senses/team").and_then(Value::as_str).and_then(|t| t.strip_prefix(TEAM_REF)).map(str::to_owned);
        let stem = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".prefab").to_ascii_lowercase();
        let swim_depth = p.pointer("/agent/desiredSwimDepth/defaultValue").and_then(Value::as_f64);
        prefabs.insert(stem, Gen2Prefab { fsm: fsm.to_owned(), refs: refs.clone(), team, swim_depth });
    }
    Ok(Gen2 { prefabs, root_motion, teams })
}

/// `j`'s `type` nodes (pre and post) extended by `add`, nulls left out.
fn extend_nodes(j: &mut Value, ty: &str, add: &Map<String, Value>) {
    for snap in ["pre", "post"] {
        for n in j.get_mut(snap).and_then(|s| s.get_mut("nodes")).and_then(Value::as_array_mut).into_iter().flatten() {
            if n.get("type").and_then(Value::as_str) != Some(ty) {
                continue;
            }
            if let Some(v) = n.get_mut("v").and_then(Value::as_object_mut) {
                // prefab_line drops nulls: a null field (no in-place clip) stays absent
                v.extend(add.iter().filter(|(_, x)| !x.is_null()).map(|(k, x)| (k.clone(), x.clone())));
            }
        }
    }
}

/// An agent tick record (prefabs.jsonl) with its agent node filled; its class names the prefab.
fn fill_agent(mut j: Value, g: &Gen2) -> Result<String, String> {
    let class = j.get("class").and_then(Value::as_str).ok_or("agent record without class")?.to_ascii_lowercase();
    let p = g.prefabs.get(&class).ok_or(format!("{class}: not in gen2.json"))?;
    let d = p.swim_depth.ok_or(format!("{class}: no agent desiredSwimDepth in gen2.json"))?;
    extend_nodes(&mut j, "RustNavMeshAgent", &Map::from_iter([(SWIM_DEPTH.to_owned(), hex(d))]));
    eprintln!("{class}: agent desiredSwimDepth {d}");
    serde_json::to_string(&j).map_err(|e| e.to_string())
}

/// `line` with its FSM or agent nodes filled; None when it is neither a hosted nor an agent record.
fn fill(line: &str, g: &Gen2) -> Result<Option<String>, String> {
    let Ok(mut j) = serde_json::from_str::<Value>(line) else { return Ok(None) };
    if j.get("fn").and_then(Value::as_str) == Some(AGENT_TICK) {
        return fill_agent(j, g).map(Some);
    }
    if !j.get("fn").and_then(Value::as_str).is_some_and(|f| HOSTED_INIT.contains(&f)) {
        return Ok(None);
    }
    let short = j.pointer(&format!("/v/{}", SHORT_NAME.replace('/', "~1"))).and_then(Value::as_str).ok_or("hosted record without ShortPrefabName")?.to_owned();
    let p = g.prefabs.get(&short).ok_or(format!("{short}: not in gen2.json"))?;
    let mut add = Map::new();
    for (field, name) in &p.refs {
        let name = name.as_str().ok_or(format!("{short} {field}: bad ref"))?;
        let rm = g.root_motion.get(name).ok_or(format!("{short} {field}: {name} not in rootMotion"))?;
        add.extend(root_motion_keys(field, rm));
    }
    if let Some(t) = &p.team {
        add.extend(team_keys(t, &g.teams)?);
    }
    let d = p.swim_depth.ok_or(format!("{short}: no agent desiredSwimDepth in gen2.json"))?;
    add.insert(format!("baseEntity.RestingAgent.{SWIM_DEPTH}"), hex(d));
    extend_nodes(&mut j, &p.fsm, &add);
    eprintln!("{short}: {} root-motion fields, team {}", p.refs.len(), p.team.as_deref().unwrap_or("-"));
    serde_json::to_string(&j).map(Some).map_err(|e| e.to_string())
}

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    let (Some(gen2), Some(dst)) = (a.get(1), a.get(2)) else {
        return Err("usage: ai-gen2-fill <gen2.json> <livestock.jsonl | prefabs.jsonl>".into());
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
