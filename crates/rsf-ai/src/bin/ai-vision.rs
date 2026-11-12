//! `ai-vision <probe.jsonl> <out-dir> [max-ticks]`: trims a vanilla AI capture (with the
//! `SenseComponent.Tick` / `UpdateEntityVisibility` probes) into the sight oracle's data
//! (docs/server/AI.md § Oracles):
//! - `vision.jsonl`: per owner its first FSM tick (the team) and its first `max-ticks` (default
//!   400) sense ticks that ran, each with its nested `CanTarget` and `UpdateEntityVisibility`;
//! - `senses.jsonl`: per owner class its first sense tick with `class` (prefab sense fields), for
//!   data/ai/prefabs-<build>.jsonl.
//!
//! Streams the capture twice (multi-GB): a light pass keeps each record's seq, depth, owner and
//! file offset; the second reads back only the chosen lines.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Seek, SeekFrom, Write};

use rsf_ai::life::record::Rec;
use rsf_ai::life::vision::ran;
use serde_json::Value;

const FSM_TICK: &str = "Rust.Ai.Gen2.FSMComponent.Tick";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    FsmTick,
    SenseTick,
    Child,
    Other,
}

struct Head {
    seq: u64,
    depth: i64,
    ent: Option<u64>,
    kind: Kind,
    off: u64,
}

fn with(line: &str, kv: &[(&str, Value)]) -> Result<String, String> {
    let mut j: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
    let o = j.as_object_mut().ok_or("record")?;
    for (k, v) in kv {
        o.insert((*k).into(), v.clone());
    }
    o.remove("user");
    if o.get("fn").and_then(Value::as_str).is_some_and(|f| f.ends_with(".CanTarget")) {
        // the oracle reads a CanTarget's entry nodes and return only
        o.remove("post");
        o.remove("t");
    }
    Ok(j.to_string())
}

fn kind(r: &Rec) -> Kind {
    if r.f == FSM_TICK {
        Kind::FsmTick
    } else if ran(r) {
        Kind::SenseTick
    } else if matches!(r.method(), "CanTarget" | "UpdateEntityVisibility") && r.f.contains("SenseComponent") {
        Kind::Child
    } else {
        Kind::Other
    }
}

/// Pass 1: every record's head, sorted by seq, and the owner classes from the probe's nodes.
fn heads(src: &str) -> Result<(Vec<Head>, HashMap<u64, String>), String> {
    let mut rd = BufReader::new(File::open(src).map_err(|e| format!("{src}: {e}"))?);
    let (mut out, mut classes, mut line, mut off) = (Vec::new(), HashMap::new(), String::new(), 0u64);
    loop {
        line.clear();
        let n = rd.read_line(&mut line).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        if let Some(r) = Rec::parse(line.trim_end()) {
            for nd in &r.nodes {
                if let (Some(id), Some(ty)) = (nd.get("id").and_then(Value::as_u64), nd.get("type").and_then(Value::as_str)) {
                    classes.entry(id).or_insert_with(|| ty.to_owned());
                }
            }
            out.push(Head { seq: r.seq, depth: r.depth, ent: r.ent, kind: kind(&r), off });
        }
        off += n as u64;
    }
    out.sort_by_key(|h| h.seq);
    Ok((out, classes))
}

fn subtree_end(h: &[Head], i: usize) -> usize {
    i + 1 + h[i + 1..].iter().take_while(|x| x.depth > h[i].depth).count()
}

/// A chosen line: its offset and the fields added to it.
type Pick = (u64, Vec<(&'static str, Value)>);

fn pick(h: &[Head], classes: &HashMap<u64, String>, max: usize) -> (BTreeMap<u64, Vec<Pick>>, BTreeMap<String, Pick>, usize) {
    let (mut out, mut senses) = (BTreeMap::<u64, Vec<Pick>>::new(), BTreeMap::new());
    let (mut ticks, mut total) = (HashMap::<u64, usize>::new(), 0);
    let mut i = 0;
    while i < h.len() {
        let Some(ent) = h[i].ent else {
            i += 1;
            continue;
        };
        let at = |d: i64| vec![("depth", d.into()), ("ent", ent.into())];
        if h[i].kind == Kind::FsmTick && !out.contains_key(&ent) {
            out.entry(ent).or_default().push((h[i].off, at(0)));
        }
        if h[i].kind != Kind::SenseTick {
            i += 1;
            continue;
        }
        let end = subtree_end(h, i);
        if let Some(class) = classes.get(&ent) {
            senses.entry(class.clone()).or_insert((h[i].off, vec![("class", class.as_str().into())]));
        }
        let n = ticks.entry(ent).or_default();
        if let (true, Some(o)) = (*n < max, out.get_mut(&ent)) {
            *n += 1;
            total += 1;
            o.push((h[i].off, at(0)));
            o.extend(h[i + 1..end].iter().filter(|x| x.kind == Kind::Child).map(|x| (x.off, at(1))));
        }
        i = end;
    }
    (out, senses, total)
}

fn emit<'a>(src: &mut BufReader<File>, path: &str, picks: impl Iterator<Item = &'a Pick>) -> Result<(), String> {
    let mut w = BufWriter::new(File::create(path).map_err(|e| format!("{path}: {e}"))?);
    let mut line = String::new();
    for (off, kv) in picks {
        src.seek(SeekFrom::Start(*off)).map_err(|e| e.to_string())?;
        line.clear();
        src.read_line(&mut line).map_err(|e| e.to_string())?;
        writeln!(w, "{}", with(line.trim_end(), kv)?).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    let (Some(src), Some(dir)) = (a.get(1), a.get(2)) else { return Err("usage: ai-vision <probe.jsonl> <out-dir> [max-ticks]".into()) };
    let max: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(400);
    let (h, classes) = heads(src)?;
    let (out, senses, total) = pick(&h, &classes, max);
    drop(h);
    let mut rd = BufReader::new(File::open(src).map_err(|e| format!("{src}: {e}"))?);
    emit(&mut rd, &format!("{dir}/vision.jsonl"), out.values().flatten())?;
    emit(&mut rd, &format!("{dir}/senses.jsonl"), senses.values())?;
    println!("ai-vision: {} owners, {total} sense ticks → vision.jsonl; {} classes → senses.jsonl", out.len(), senses.len());
    Ok(())
}
