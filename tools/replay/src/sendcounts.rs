//! Per-entity send counts: for each entity `idmap.json` pairs, each S2C message type's deliveries over the
//! window (paired connections only; ours' window = vanilla's length from `ours_origin`), a [`Row`] where one
//! side sends ≥ [`RATIO`]× the other and ≥ [`MIN`]. The regress gate ratchets them against
//! data/replay-sendcount-known.toml (`regress/sendcount.rs`; docs/net/replay/REGRESS.md § Send counts).
//! `replay sendcounts <run dir>… [--ratio R] [--min N] [--names F]` prints them.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::ExitCode;

use capdiff::names::Names;
use capdiff::session;
use rsf_net::{Direction, Packet};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::regress::{flag, parse_flags};

pub const RATIO: f64 = 3.0;
pub const MIN: usize = 50;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub vanilla_id: u64,
    pub ours_id: u64,
    pub prefab: String,
    /// `Entities`, `EntityPosition`, … or `RPC <name>`.
    pub message: String,
    pub vanilla: usize,
    pub ours: usize,
}

impl Row {
    /// The side sending more: `ours` or `vanilla`.
    pub fn more(&self) -> &'static str {
        if self.ours > self.vanilla { "ours" } else { "vanilla" }
    }

    pub fn ratio(&self) -> f64 {
        self.vanilla.max(self.ours) as f64 / self.vanilla.min(self.ours).max(1) as f64
    }
}

impl std::fmt::Display for Row {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (v, o, r) = (self.vanilla, self.ours, self.ratio());
        write!(f, "{}→{}\t{}\t{}\tvanilla {v}\tours {o}\t×{r:.1}", self.vanilla_id, self.ours_id, self.prefab, self.message)
    }
}

/// A run's rows, or why it has none to judge.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub enum Measured {
    #[default]
    NotRun,
    /// [`unmeasurable`]'s reason.
    Skipped(String),
    Rows(Vec<Row>),
}

impl Measured {
    pub fn rows(&self) -> &[Row] {
        match self {
            Self::Rows(r) => r,
            _ => &[],
        }
    }
}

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
    let ratio: f64 = flag(&flags, "ratio").map_or(Ok(RATIO), str::parse).map_err(|e| format!("--ratio: {e}"))?;
    let min: usize = flag(&flags, "min").map_or(Ok(MIN), str::parse).map_err(|e| format!("--min: {e}"))?;
    let loaded;
    let names = match flag(&flags, "names") {
        Some(p) => {
            loaded = Names::load(p).unwrap_or_default();
            &loaded
        }
        None => default_names(),
    };
    let mut flagged = 0;
    for d in &dirs {
        match rows(Path::new(d), ratio, min, names) {
            Ok(rows) => {
                flagged += rows.len();
                rows.iter().for_each(|r| println!("{d}\t{r}"));
            }
            Err(e) => eprintln!("{d}: skipped: {e}"),
        }
    }
    Ok(flagged)
}

/// The build's stringpool (prefab and RPC names), loaded once.
pub fn default_names() -> &'static Names {
    static N: std::sync::OnceLock<Names> = std::sync::OnceLock::new();
    N.get_or_init(|| Names::load(&format!("{}/stringpool.json", rsf_server::config::DEFAULT_TRUTH)).unwrap_or_default())
}

/// What a run dir lacks to be counted: no `idmap.json` (runs without end saves pair nothing), ours'
/// or vanilla's capture. Such a run is unmeasured, not failed.
pub fn unmeasurable(dir: &Path) -> Option<String> {
    let tap = dir.parent().map(|p| p.join("tap.jsonl"));
    [dir.join("idmap.json"), dir.join("ours.jsonl"), dir.join("report.json")]
        .into_iter()
        .chain(tap)
        .find(|p| !p.exists())
        .map(|p| format!("no {}", p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())))
}

/// A run dir's flagged rows (its entry dir holds vanilla's `tap.jsonl`), largest ratio first.
pub fn rows(dir: &Path, ratio: f64, min: usize, names: &Names) -> Result<Vec<Row>, String> {
    let report: Value = read_json(&dir.join("report.json"))?;
    let w = &report["window"];
    let (Some(start), Some(end), Some(oo)) = (w["start"].as_f64(), w["end"].as_f64(), w["ours_origin"].as_f64()) else {
        return Err("report.json has no window".into());
    };
    let conns = report["connections"].as_array().ok_or("report.json has no connections")?;
    let van_conns: HashSet<u64> = conns.iter().filter_map(|c| c["conn"].as_u64()).collect();
    let ours_conns: HashSet<u64> = conns.iter().filter_map(|c| c["ours_conn"].as_u64()).collect();
    let idmap = read_json(&dir.join("idmap.json"))?;
    let to_vanilla: HashMap<u64, u64> =
        idmap["net"].as_object().into_iter().flatten().filter_map(|(v, o)| Some((o.as_u64()?, v.parse().ok()?))).collect();
    let to_ours: HashMap<u64, u64> = to_vanilla.iter().map(|(&o, &v)| (v, o)).collect();
    let mut prefab = HashMap::new();
    let tap = dir.parent().ok_or("run dir has no entry dir")?.join("tap.jsonl");
    let van = counts(&tap, (start, end), &van_conns, &|id| Some(id), names, &mut prefab)?;
    let ours = counts(&dir.join("ours.jsonl"), (oo, oo + (end - start)), &ours_conns, &|id| to_vanilla.get(&id).copied(), names, &mut HashMap::new())?;
    let keys: HashSet<&(u64, String)> = van.keys().chain(ours.keys()).filter(|(id, _)| to_ours.contains_key(id)).collect();
    let mut out: Vec<Row> = keys
        .into_iter()
        .map(|k| Row {
            vanilla_id: k.0,
            ours_id: to_ours[&k.0],
            prefab: prefab.get(&k.0).map_or_else(|| "?".to_owned(), |&p| names.get(p)),
            message: k.1.clone(),
            vanilla: van.get(k).copied().unwrap_or(0),
            ours: ours.get(k).copied().unwrap_or(0),
        })
        .filter(|r| r.vanilla.max(r.ours) >= min && r.ratio() >= ratio)
        .collect();
    out.sort_by(|a, b| b.ratio().total_cmp(&a.ratio()).then_with(|| (a.vanilla_id, &a.message).cmp(&(b.vanilla_id, &b.message))));
    Ok(out)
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
