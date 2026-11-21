//! `replay groups <run dir> [--tap F] [--names F] [--top N] [--prefab S] [--steps V,O] [--passes]`: the entities only one
//! side ever sends (any connection's `Entities`), ours' ids through `idmap.json`, counted by prefab
//! with the network group each was last sent in. A group's member count is what the budgeted
//! `Networkable.UpdateSubscriptions` spends, so these are the membership gaps that move its steps.
//! docs/net/replay/STREAMS.md § Groups.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use capdiff::names::Names;
use capdiff::session;
use rsf_net::{Direction, Packet};
use serde_json::Value;

use crate::regress::{flag, parse_flags};

/// Each entity's prefab and the group it was last sent in.
type Sends = HashMap<u64, (u32, u32)>;

pub fn main(args: &[String]) -> ExitCode {
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("groups: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let (pos, flags) = parse_flags(args, &["passes"])?;
    let [dir] = pos.as_slice() else {
        return Err("usage: replay groups <run dir> [--tap F] [--names F] [--top N] [--prefab S]".into());
    };
    let dir = Path::new(dir);
    let tap = flag(&flags, "tap").map_or_else(|| dir.parent().unwrap_or(dir).join("tap.jsonl"), PathBuf::from);
    let default_names = format!("{}/stringpool.json", rsf_server::config::DEFAULT_TRUTH);
    let names = Names::load(flag(&flags, "names").unwrap_or(&default_names)).unwrap_or_default();
    let top: usize = flag(&flags, "top").map_or(Ok(20), str::parse).map_err(|e| format!("--top: {e}"))?;
    let only = flag(&flags, "prefab");
    if flag(&flags, "passes").is_some() {
        crate::groups_passes::print(dir, &tap, top)?;
        return crate::clock_ticks::realtime::print(&tap, top);
    }
    let to_vanilla = ours_to_vanilla(&dir.join("idmap.json"));
    if let Some(conns) = flag(&flags, "steps") {
        return crate::groups_steps::print(&tap, &dir.join("ours.jsonl"), conns, top, &to_vanilla, &names);
    }
    let van = sends(&tap)?;
    let ours = sends(&dir.join("ours.jsonl"))?;
    let ours: Sends = ours.into_iter().map(|(id, v)| (to_vanilla.get(&id).copied().unwrap_or(id), v)).collect();
    println!("groups: vanilla {} sends {} entities, ours {} {}", tap.display(), van.len(), dir.display(), ours.len());
    for (side, a, b) in [("vanilla-only", &van, &ours), ("ours-only", &ours, &van)] {
        let mut by_prefab: BTreeMap<String, Vec<(u64, u32)>> = BTreeMap::new();
        for (&id, &(prefab, group)) in a.iter().filter(|(id, _)| !b.contains_key(id)) {
            by_prefab.entry(names.get(prefab)).or_default().push((id, group));
        }
        let mut rows: Vec<_> = by_prefab.into_iter().filter(|(p, _)| only.is_none_or(|s| p.contains(s))).collect();
        rows.sort_by_key(|(p, v)| (std::cmp::Reverse(v.len()), p.clone()));
        println!("{side}: {} entities, {} prefabs", rows.iter().map(|(_, v)| v.len()).sum::<usize>(), rows.len());
        for (prefab, mut v) in rows.into_iter().take(top) {
            v.sort_unstable();
            let ex: Vec<String> = v.iter().take(4).map(|(id, g)| format!("{id} g{g}")).collect();
            println!("  {:>4}× {prefab}  {}", v.len(), ex.join(" "));
        }
    }
    Ok(())
}

fn sends(path: &Path) -> Result<Sends, String> {
    let recs = session::load(&path.display().to_string())?;
    let mut out = Sends::new();
    for r in recs.iter().filter(|r| r.dir == "out" && r.ty == "Entities") {
        if let Ok(Packet::Entities(e)) = Packet::decode(Direction::ServerToClient, &r.raw)
            && let Some(n) = &e.entity.base_networkable
        {
            out.insert(n.uid.0, (n.prefab_id, n.group));
        }
    }
    Ok(out)
}

/// `idmap.json`'s `net` (vanilla → ours) reversed; empty without one.
fn ours_to_vanilla(path: &Path) -> HashMap<u64, u64> {
    let j: Value = std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    j.get("net").and_then(Value::as_object).into_iter().flatten().filter_map(|(v, o)| Some((o.as_u64()?, v.parse().ok()?))).collect()
}
