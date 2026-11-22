//! `ai-prefab-states <probe.jsonl> <prefabs.jsonl>`: adds to `prefabs.jsonl` (rsf_ai::prefab) the
//! first `FSMStateBase.OnStateEnter` record of each (class, state) it lacks, from a probe capture
//! with data/vector-probes/ai-states.toml (a warm repro vanilla: sleeps, chicken idles, deaths
//! the oracle capture's first lives never reached), and the hosted FSMs' `InitShared` records
//! ([`HOSTED_INIT`]). Streams the capture; rewrites the file (created when missing).

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};

use rsf_ai::life::record::Rec;
use rsf_ai::prefab::CLASS;
use serde_json::Value;

/// The server-hosted FSMs' `InitShared` (data/vector-probes/ai-livestock.toml): one record per class
/// with every serialized state field, into data/ai/livestock-<build>.jsonl. Gotcha: never into
/// prefabs-<build>.jsonl, whose classes get a BasicAnimalFsm brain.
const HOSTED_INIT: [&str; 3] = ["Rust.Ai.Gen2.LivestockAnimalFSM.InitShared", "Rust.Ai.Gen2.JellyfishFSM.InitShared", "Rust.Ai.Gen2.SeaTurtleFSM.InitShared"];
const INIT: &str = "InitShared";

/// `line` as a prefab record: owner-local, nulls dropped, with its class.
fn prefab_line(line: &str, ent: u64, class: &str) -> Option<String> {
    let mut j: Value = serde_json::from_str(line).ok()?;
    for snap in ["pre", "post"] {
        for n in j.get_mut(snap).and_then(|s| s.get_mut("nodes")).and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(v) = n.get_mut("v").and_then(Value::as_object_mut) {
                v.retain(|_, x| !x.is_null());
            }
        }
    }
    let o = j.as_object_mut()?;
    o.insert("depth".into(), 1.into());
    o.insert("local".into(), 1.into());
    o.insert("ent".into(), ent.into());
    o.insert(CLASS.into(), class.into());
    o.remove("user");
    serde_json::to_string(&j).ok()
}

/// The BasicAnimalFsm owner classes by prefab (ai-states.toml records carry no entity node).
fn class_of_prefab(short: &str) -> Option<String> {
    let c = match short {
        "bear" => "Bear",
        "polarbear" => "PolarBear",
        "boar" => "Boar",
        "stag" => "Stag",
        "chicken" => "Chicken",
        "cow" => "Cow",
        "sheep" => "Sheep",
        "jellyfish" => "Jellyfish",
        "seaturtle" => "SeaTurtle",
        _ => return None,
    };
    Some(c.to_owned())
}

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    let (Some(src), Some(dst)) = (a.get(1), a.get(2)) else {
        return Err("usage: ai-prefab-states <probe.jsonl> <prefabs.jsonl>".into());
    };
    let old = std::fs::read_to_string(dst).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(String::new()) } else { Err(e) }).map_err(|e| format!("{dst}: {e}"))?;
    let mut have: HashSet<(String, String)> = HashSet::new();
    for l in old.lines() {
        if let Some(c) = serde_json::from_str::<Value>(l).ok().filter(|j| j.get("fn").and_then(Value::as_str).is_some_and(|f| HOSTED_INIT.contains(&f))).and_then(|j| j.get(CLASS)?.as_str().map(str::to_owned)) {
            have.insert((c, INIT.to_owned()));
        }
        let Some(r) = Rec::parse(l) else { continue };
        let class = serde_json::from_str::<Value>(l).ok().and_then(|j| j.get(CLASS)?.as_str().map(str::to_owned));
        if let (Some(c), Some(s), "OnStateEnter") = (class, r.name("this.Name"), r.method()) {
            have.insert((c, s.to_owned()));
        }
    }
    let file = std::fs::File::open(src).map_err(|e| format!("{src}: {e}"))?;
    let mut classes: HashMap<u64, String> = HashMap::new();
    let mut added = Vec::new();
    for line in std::io::BufReader::new(file).lines() {
        let line = line.map_err(|e| e.to_string())?;
        let Some(r) = Rec::parse(&line) else { continue };
        for node in &r.nodes {
            if let (Some(id), Some(ty)) = (node.get("id").and_then(Value::as_u64), node.get("type").and_then(Value::as_str)) {
                classes.entry(id).or_insert_with(|| ty.to_owned());
            }
        }
        if HOSTED_INIT.contains(&r.f.as_str()) {
            let (Some(ent), Some(class)) = (r.ent, r.name("this.baseEntity.ShortPrefabName").and_then(class_of_prefab)) else { continue };
            if have.insert((class.clone(), INIT.to_owned())) {
                eprintln!("+ {class} {INIT}");
                added.push(prefab_line(&line, ent, &class).ok_or("bad record")?);
            }
            continue;
        }
        let (Some(ent), Some(state), "OnStateEnter") = (r.ent, r.name("this.Name"), r.method()) else { continue };
        let Some(class) = classes.get(&ent).cloned().or_else(|| class_of_prefab(r.name("this.Owner.ShortPrefabName")?)) else { continue };
        if have.insert((class.clone(), state.to_owned())) {
            eprintln!("+ {class} {state}");
            added.push(prefab_line(&line, ent, &class).ok_or("bad record")?);
        }
    }
    let mut out = std::io::BufWriter::new(std::fs::File::create(dst).map_err(|e| format!("{dst}: {e}"))?);
    for l in old.lines().map(str::to_owned).chain(added.iter().cloned()) {
        writeln!(out, "{l}").map_err(|e| e.to_string())?;
    }
    eprintln!("ai-prefab-states: {} added", added.len());
    Ok(())
}
