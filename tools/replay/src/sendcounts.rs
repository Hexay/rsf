//! Per-entity send counts: for each entity `idmap.json` pairs, each S2C message type's deliveries over the
//! window (`paired.rs`), a [`Row`] where one side sends ≥ [`RATIO`]× the other and ≥ [`MIN`]. The regress
//! gate ratchets them against data/replay-sendcount-known.toml (`regress/sendcount.rs`;
//! docs/net/replay/REGRESS.md § Send counts).
//! `replay sendcounts <run dir>… [--ratio R] [--min N] [--names F]` prints them.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::ExitCode;

use capdiff::names::Names;
use rsf_net::Packet;
use serde::{Deserialize, Serialize};

use crate::paired::{Run, Viewer};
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
    /// [`crate::paired::unmeasurable`]'s reason.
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

/// A run dir's flagged rows, largest ratio first.
pub fn rows(dir: &Path, ratio: f64, min: usize, names: &Names) -> Result<Vec<Row>, String> {
    let run = Run::load(dir)?;
    let mut prefab = HashMap::new();
    let (mut van, mut ours) = (Counts::new(), Counts::new());
    run.each_vanilla(|p, to| count(p, to, |id| run.pairs.ours(id).map(|_| id), names, &mut prefab, &mut van))?;
    run.each_ours(|p, to| count(p, to, |id| run.pairs.vanilla(id), names, &mut HashMap::new(), &mut ours))?;
    let keys: HashSet<&(u64, String)> = van.keys().chain(ours.keys()).collect();
    let mut out: Vec<Row> = keys
        .into_iter()
        .filter_map(|k| Some((k, run.pairs.ours(k.0)?)))
        .map(|(k, ours_id)| Row {
            vanilla_id: k.0,
            ours_id,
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

/// Adds `p`'s deliveries under its vanilla id (`id` maps the side's own) and message key.
fn count(p: &Packet, to: &[Viewer], id: impl Fn(u64) -> Option<u64>, names: &Names, prefab: &mut HashMap<u64, u32>, out: &mut Counts) {
    // prefabs from the whole file: an entity first sent before the window still gets one
    let Some((raw_id, key)) = subject(p, names, prefab) else { return };
    if to.is_empty() {
        return;
    }
    if let Some(v) = id(raw_id) {
        *out.entry((v, key)).or_default() += to.len();
    }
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
