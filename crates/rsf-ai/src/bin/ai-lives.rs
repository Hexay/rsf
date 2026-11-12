//! `ai-lives <probe.jsonl> <out.jsonl> [max-ticks]`: keeps the records the FSM oracle reads
//! (life::record::stream) of every BasicAnimalFsm life born in the capture, each cut after
//! `max-ticks` kept ticks (default: all), gate-refused ticks dropped (data/ai-lives/). Kept lines
//! carry their owner and owner-local depth (`"local":1`, life::record::inherit_owners).

use std::collections::HashMap;
use std::io::Write;

use rsf_ai::life;
use rsf_ai::life::record::Rec;
use serde_json::Value;

const TICK: &str = "Rust.Ai.Gen2.FSMComponent.Tick";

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
            let top = matches!(r.method(), "Tick" | "SetState" | "Hurt" | "OnDied" | "DoDamage" | "StartRagdoll");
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

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    let (Some(src), Some(dst)) = (a.get(1), a.get(2)) else {
        return Err("usage: ai-lives <probe.jsonl> <out.jsonl> [max-ticks]".into());
    };
    let max: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
    let text = std::fs::read_to_string(src).map_err(|e| format!("{src}: {e}"))?;
    let mut keep: HashMap<u64, (i64, u64)> = HashMap::new();
    for (ent, recs) in life::by_entity(&text) {
        let s = life::record::stream(recs);
        if life::is_basic_birth(&s) {
            keep.extend(walked(&s, max).into_iter().map(|r| (r.seq, (r.depth, ent))));
        }
    }
    let mut out = std::io::BufWriter::new(std::fs::File::create(dst).map_err(|e| format!("{dst}: {e}"))?);
    let mut n = 0;
    for line in text.lines() {
        let Some(r) = Rec::parse(line) else { continue };
        if let Some(&(depth, ent)) = keep.get(&r.seq) {
            let l = localized(line, depth, ent).ok_or_else(|| format!("#{}: not a record", r.seq))?;
            writeln!(out, "{l}").map_err(|e| e.to_string())?;
            n += 1;
        }
    }
    println!("ai-lives: {n} records → {dst}");
    Ok(())
}
