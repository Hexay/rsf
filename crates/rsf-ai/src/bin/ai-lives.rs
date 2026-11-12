//! `ai-lives <probe-f.jsonl> <agent-ticks.jsonl> <out-dir> [max-ticks]`: trims a vanilla AI capture
//! into the oracle's data (data/ai-lives/, docs/server/AI.md § Oracles):
//! - `basic.jsonl`: the records the FSM oracle reads (life::record::stream) of every BasicAnimalFsm
//!   life born in the capture, each cut after `max-ticks` kept ticks, gate-refused ticks dropped,
//!   plus each life's first `RustNavMeshAgent.Tick` (the agent's prefab fields and birth pose).
//!   Kept lines carry their owner and owner-local depth (`"local":1`, life::record::inherit_owners);
//! - `nav.jsonl`: the default navmesh's NavTap records from the det start `Save` on, each stamped
//!   with the frame it ran in;
//! - `clock.jsonl`: `Time.smoothDeltaTime` per frame (the agents' no-path speed decay reads it).
//!
//! `probe-f.jsonl` = probe.jsonl minus depth-0 `CanTarget`/`ClearTarget`, `RustNavMeshAgent.Tick`
//! and `PlayServerTick`; `agent-ticks.jsonl` = its `RustNavMeshAgent.Tick` lines.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, Write};

use rsf_ai::life;
use rsf_ai::life::record::Rec;
use serde_json::Value;

const TICK: &str = "Rust.Ai.Gen2.FSMComponent.Tick";
const NAV: &str = "Rust.Ai.Gen2.Nav.RustNavmesh.";

/// The records of one life the oracle walks: ticks, the birth, hurts, deaths, bites and their calls.
fn walked(s: &[Rec], max: usize) -> Vec<&Rec> {
    // a tick the refresh gate turned away changes nothing: left out (most of the file)
    let gated = |i: usize| {
        let r = &s[i];
        r.f == TICK
            && s.get(i + 1).is_none_or(|n| n.depth <= r.depth)
            && r.pre.get("nextRefreshTime") == r.post.get("nextRefreshTime")
    };
    let mut inside: Option<i64> = None;
    let walked: Vec<bool> = s
        .iter()
        .map(|r| {
            if inside.is_some_and(|d| r.depth > d) {
                return true;
            }
            let top = matches!(r.method(), "Tick" | "SetState" | "Hurt" | "OnDied" | "DoDamage" | "StartRagdoll")
                || life::targeting::is_checked(r);
            inside = top.then_some(r.depth);
            top
        })
        .collect();
    let mut ticks = 0;
    (0..s.len())
        .filter(|&i| walked[i] && !gated(i))
        .take_while(|&i| {
            ticks += usize::from(s[i].f == TICK);
            ticks <= max
        })
        .map(|i| &s[i])
        .collect()
}

/// `line` with the owner-local depth and owner, and without the state paths that are null for
/// this record's type (most of a state probe's keys).
fn localized(line: &str, depth: i64, ent: u64) -> Option<String> {
    let mut j: Value = serde_json::from_str(line).ok()?;
    for snap in ["pre", "post"] {
        for n in j.get_mut(snap).and_then(|s| s.get_mut("nodes")).and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(v) = n.get_mut("v").and_then(Value::as_object_mut) {
                v.retain(|_, x| !x.is_null());
            }
        }
    }
    let o = j.as_object_mut()?;
    o.insert("depth".into(), depth.into());
    o.insert("local".into(), 1.into());
    o.insert("ent".into(), ent.into());
    o.remove("user");
    serde_json::to_string(&j).ok()
}

fn create(dir: &str, name: &str) -> Result<std::io::BufWriter<std::fs::File>, String> {
    let p = format!("{dir}/{name}");
    Ok(std::io::BufWriter::new(std::fs::File::create(&p).map_err(|e| format!("{p}: {e}"))?))
}

/// What the agent-tick file gives: each kept life's first record, the per-frame smoothDeltaTime and
/// (seq, frame) marks for stamping the nav records.
struct Ticks {
    first: Vec<String>,
    sdt: BTreeMap<u64, String>,
    marks: Vec<(u64, u64)>,
}

fn read_ticks(path: &str, lives: &HashMap<u64, ()>) -> Result<Ticks, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let mut t = Ticks { first: Vec::new(), sdt: BTreeMap::new(), marks: Vec::new() };
    let mut seen: HashMap<u64, ()> = HashMap::new();
    for line in std::io::BufReader::new(file).lines() {
        let line = line.map_err(|e| e.to_string())?;
        let Some(r) = Rec::parse(&line) else { continue };
        let Some(frame) = r.frame else { continue };
        if t.marks.last().is_none_or(|m| m.1 != frame) {
            t.marks.push((r.seq, frame));
        }
        let j: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        if let Some(s) = j.pointer("/pre/s/UnityEngine.Time.smoothDeltaTime").and_then(Value::as_str) {
            t.sdt.entry(frame).or_insert_with(|| s.to_owned());
        }
        if let Some(e) = r.ent.filter(|e| lives.contains_key(e) && !seen.contains_key(e)) {
            seen.insert(e, ());
            t.first.push(localized(&line, 0, e).ok_or("bad agent tick")?);
        }
    }
    Ok(t)
}

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    let (Some(src), Some(ticks), Some(dir)) = (a.get(1), a.get(2), a.get(3)) else {
        return Err("usage: ai-lives <probe-f.jsonl> <agent-ticks.jsonl> <out-dir> [max-ticks]".into());
    };
    let max: usize = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
    let text = std::fs::read_to_string(src).map_err(|e| format!("{src}: {e}"))?;
    let mut keep: HashMap<u64, (i64, u64)> = HashMap::new();
    let mut lives: HashMap<u64, ()> = HashMap::new();
    for (ent, recs) in life::by_entity(&text) {
        let s = life::record::stream(recs);
        if life::is_basic_birth(&s) {
            lives.insert(ent, ());
            keep.extend(walked(&s, max).into_iter().map(|r| (r.seq, (r.depth, ent))));
        }
    }
    let t = read_ticks(ticks, &lives)?;
    let mut marks = t.marks;
    let (mut out, mut nav) = (create(dir, "basic.jsonl")?, create(dir, "nav.jsonl")?);
    let (mut n, mut nn, mut saved) = (0, 0, false);
    let mut classes: HashMap<u64, String> = HashMap::new();
    let mut firsts: BTreeMap<(u64, String), String> = BTreeMap::new();
    let mut nav_lines: Vec<(u64, String)> = Vec::new();
    let w = |o: &mut std::io::BufWriter<std::fs::File>, l: &str| writeln!(o, "{l}").map_err(|e| e.to_string());
    for line in text.lines() {
        let Some(r) = Rec::parse(line) else { continue };
        if let Some(f) = r.frame {
            marks.push((r.seq, f));
        }
        for node in &r.nodes {
            if let (Some(id), Some(ty)) = (node.get("id").and_then(Value::as_u64), node.get("type").and_then(Value::as_str)) {
                classes.entry(id).or_insert_with(|| ty.to_owned());
            }
        }
        if let Some(&(depth, ent)) = keep.get(&r.seq) {
            let l = localized(line, depth, ent).ok_or_else(|| format!("#{}: not a record", r.seq))?;
            let key = match r.method() {
                "Tick" if r.f == TICK => Some(String::new()),
                "OnStateEnter" => r.name("this.Name").map(str::to_owned),
                _ => None,
            };
            if let Some(k) = key.filter(|k| !firsts.contains_key(&(ent, k.clone()))) {
                firsts.insert((ent, k), l.clone());
            }
            w(&mut out, &l)?;
            n += 1;
        }
        saved |= r.f == "Rust.Ai.Gen2.Nav.RustNavmesh.Save";
        if saved && r.f.starts_with(NAV) && r.v.get("nav").and_then(Value::as_str) == Some("default") {
            nav_lines.push((r.seq, line.to_owned()));
        }
    }
    for l in &t.first {
        w(&mut out, l)?;
        let ent = serde_json::from_str::<Value>(l).ok().and_then(|j| j.get("ent")?.as_u64()).unwrap_or(0);
        firsts.insert((ent, "agent".into()), l.clone());
    }
    let np = write_prefabs(dir, &firsts, &classes)?;
    marks.sort_unstable();
    for (seq, line) in &nav_lines {
        let i = marks.partition_point(|m| m.0 < *seq);
        let Some(&(_, frame)) = i.checked_sub(1).and_then(|i| marks.get(i)) else { continue };
        let mut j: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        j.as_object_mut().ok_or("nav record")?.insert("frame".into(), frame.into());
        w(&mut nav, &j.to_string())?;
        nn += 1;
    }
    let mut clock = create(dir, "clock.jsonl")?;
    for (f, s) in &t.sdt {
        w(&mut clock, &format!("{{\"frame\":{f},\"sdt\":\"{s}\"}}"))?;
    }
    println!(
        "ai-lives: {n} records + {} agents → basic.jsonl, {nn} → nav.jsonl, {} frames → clock.jsonl, {np} classes → prefabs.jsonl",
        t.first.len(),
        t.sdt.len()
    );
    Ok(())
}

/// `prefabs.jsonl` (rsf_ai::prefab): the first life of each owner class, its first FSM tick,
/// agent tick and state entries, each with the class.
fn write_prefabs(dir: &str, firsts: &BTreeMap<(u64, String), String>, classes: &HashMap<u64, String>) -> Result<usize, String> {
    let mut out = create(dir, "prefabs.jsonl")?;
    let mut done: HashMap<String, u64> = HashMap::new();
    for ((ent, _), line) in firsts {
        let Some(class) = classes.get(ent) else { continue };
        if *done.entry(class.clone()).or_insert(*ent) != *ent {
            continue;
        }
        let mut j: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        j.as_object_mut().ok_or("record")?.insert(rsf_ai::prefab::CLASS.into(), class.as_str().into());
        writeln!(out, "{j}").map_err(|e| e.to_string())?;
    }
    Ok(done.len())
}
