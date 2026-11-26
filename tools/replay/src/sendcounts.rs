//! `replay sendcounts <run dir>… [--ratio R] [--min N] [--names F]`: per entity `idmap.json` pairs, each
//! S2C message type's deliveries over the window (paired connections only, ours' window = vanilla's length
//! from `ours_origin`), flagged when one side sends ≥ R× the other and ≥ N (default 3×, 50). Report-only.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::ExitCode;

use capdiff::names::Names;
use capdiff::session;
use rsf_net::{Direction, Packet};
use serde_json::Value;

use crate::regress::{flag, parse_flags};

/// (vanilla net id, message key) → deliveries.
type Counts = HashMap<(u64, String), usize>;

pub fn main(args: &[String]) -> ExitCode {
    match run(args) {
        Ok(n) => {
            println!("sendcounts: {n} flagged");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("sendcounts: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<usize, String> {
    let (dirs, flags) = parse_flags(args, &[])?;
    if dirs.is_empty() {
        return Err("usage: replay sendcounts <run dir>… [--ratio R] [--min N] [--names F]".into());
    }
    let ratio: f64 = flag(&flags, "ratio").map_or(Ok(3.0), str::parse).map_err(|e| format!("--ratio: {e}"))?;
    let min: usize = flag(&flags, "min").map_or(Ok(50), str::parse).map_err(|e| format!("--min: {e}"))?;
    let default_names = format!("{}/stringpool.json", rsf_server::config::DEFAULT_TRUTH);
    let names = Names::load(flag(&flags, "names").unwrap_or(&default_names)).unwrap_or_default();
    let mut flagged = 0;
    for d in &dirs {
        match dir_rows(Path::new(d), ratio, min, &names) {
            Ok(rows) => {
                flagged += rows.len();
                rows.iter().for_each(|r| println!("{d}\t{r}"));
            }
            Err(e) => eprintln!("{d}: skipped: {e}"),
        }
    }
    Ok(flagged)
}

/// `<vanilla id>→<ours id> <prefab> <message> vanilla V ours O` per flagged pair, largest ratio first.
fn dir_rows(dir: &Path, ratio: f64, min: usize, names: &Names) -> Result<Vec<String>, String> {
    let report: Value = read_json(&dir.join("report.json"))?;
    let w = &report["window"];
    let (Some(start), Some(end), Some(oo)) = (w["start"].as_f64(), w["end"].as_f64(), w["ours_origin"].as_f64()) else {
        return Err("report.json has no window".into());
    };
    let conns = report["connections"].as_array().ok_or("report.json has no connections")?;
    let van_conns: HashSet<u64> = conns.iter().filter_map(|c| c["conn"].as_u64()).collect();
    let ours_conns: HashSet<u64> = conns.iter().filter_map(|c| c["ours_conn"].as_u64()).collect();
    let net = read_json(&dir.join("idmap.json"))?;
    let to_vanilla: HashMap<u64, u64> =
        net["net"].as_object().into_iter().flatten().filter_map(|(v, o)| Some((o.as_u64()?, v.parse().ok()?))).collect();
    let mut prefab = HashMap::new();
    let tap = dir.parent().ok_or("run dir has no entry dir")?.join("tap.jsonl");
    let van = counts(&tap, (start, end), &van_conns, &|id| Some(id), names, &mut prefab)?;
    let ours = counts(&dir.join("ours.jsonl"), (oo, oo + (end - start)), &ours_conns, &|id| to_vanilla.get(&id).copied(), names, &mut HashMap::new())?;
    let paired: HashSet<u64> = to_vanilla.values().copied().collect();
    let keys: HashSet<&(u64, String)> = van.keys().chain(ours.keys()).filter(|(id, _)| paired.contains(id)).collect();
    let mut rows: Vec<(f64, String)> = keys
        .into_iter()
        .filter_map(|k| {
            let (v, o) = (van.get(k).copied().unwrap_or(0), ours.get(k).copied().unwrap_or(0));
            let r = v.max(o) as f64 / v.min(o).max(1) as f64;
            (v.max(o) >= min && r >= ratio).then(|| {
                let ours_id = to_vanilla.iter().find(|&(_, &x)| x == k.0).map_or(0, |(&o, _)| o);
                let p = prefab.get(&k.0).map_or_else(|| "?".to_owned(), |&p| names.get(p));
                (r, format!("{}→{ours_id}\t{p}\t{}\tvanilla {v}\tours {o}\t×{r:.1}", k.0, k.1))
            })
        })
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    Ok(rows.into_iter().map(|(_, s)| s).collect())
}

/// Deliveries per (vanilla id, message key) with `t` in `span`, to `conns` only; `id` maps a side's net id to vanilla's.
fn counts(
    path: &Path,
    (from, to): (f64, f64),
    conns: &HashSet<u64>,
    id: &dyn Fn(u64) -> Option<u64>,
    names: &Names,
    prefab: &mut HashMap<u64, u32>,
) -> Result<Counts, String> {
    let mut out = Counts::new();
    for r in session::load(&path.display().to_string())? {
        if r.dir != "out" || r.fake {
            continue;
        }
        // prefabs from the whole file: an entity first sent before the window still gets one
        let Ok(p) = Packet::decode(Direction::ServerToClient, &r.raw) else { continue };
        let Some((raw_id, key)) = subject(&p, names, prefab) else { continue };
        let n = if r.conns.is_empty() { usize::from(conns.contains(&r.conn)) } else { r.conns.iter().filter(|c| conns.contains(c)).count() };
        if n == 0 || r.t < from || r.t > to {
            continue;
        }
        if let Some(v) = id(raw_id) {
            *out.entry((v, key)).or_default() += n;
        }
    }
    Ok(out)
}

/// The entity a S2C message is about and its count key (`RPC <name>` per RPC); records Entities' prefab.
fn subject(p: &Packet, names: &Names, prefab: &mut HashMap<u64, u32>) -> Option<(u64, String)> {
    Some(match p {
        Packet::Entities(e) => {
            let n = e.entity.base_networkable.as_ref()?;
            prefab.insert(n.uid.0, n.prefab_id);
            (n.uid.0, "Entities".into())
        }
        Packet::EntityPosition(e) => (e.id, "EntityPosition".into()),
        Packet::EntityDestroy(e) => (e.id, "EntityDestroy".into()),
        Packet::GroupChange(e) => (e.id, "GroupChange".into()),
        Packet::EntityFlags(e) => (e.id, "EntityFlags".into()),
        Packet::RpcMessage(e) => (e.entity, format!("RPC {}", names.get(e.name_id))),
        Packet::SyncVar(e) => (e.entity, "SyncVar".into()),
        Packet::PackedSyncVar(e) => (e.entity, "PackedSyncVar".into()),
        _ => return None,
    })
}

fn read_json(p: &Path) -> Result<Value, String> {
    let s = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_str(&s).map_err(|e| format!("{}: {e}", p.display()))
}
