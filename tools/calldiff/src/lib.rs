//! The first call where ours and vanilla part, frame by frame: vanilla's `probe.jsonl` captured
//! with a `replay calldiff gen` file (`frame = true`), ours' `trace.jsonl` from the replay of
//! that window (`+rsf.trace` of the same file). docs/net/REPLAY.md § Which tool.
//!
//! An engine-free crate so iterating on the analysis builds only it: `cargo run -p calldiff --
//! <probe.jsonl> <trace.jsonl> …`; `replay calldiff` resolves entries and run dirs, then calls [`run`].

mod align;
mod fns_json;
mod load;
mod report;
mod structural;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

pub const USAGE: &str = "[--idmap F] [--user SteamID] [--shift 0.15] [--from S] [--context 4] [--next 5] [--all] [--json F]";

#[derive(Debug, Clone)]
pub struct Opts {
    /// Vanilla net id → ours' (`idmap.json`); `None`: beside ours' trace, else identity.
    pub idmap: Option<PathBuf>,
    pub user: Option<u64>,
    /// A missing call with an extra twin this many seconds away is `moved`, not a divergence.
    pub shift: f32,
    /// The pick starts this many seconds past the first compared frame (a known action's time).
    pub from: f32,
    pub context: usize,
    pub next: usize,
    /// Structural and per-frame fns may be the divergence too.
    pub all: bool,
    pub json: Option<PathBuf>,
}

impl Opts {
    /// From `--key value` pairs (`all` a switch); unknown keys are an error.
    pub fn parse(flags: &[(String, String)]) -> Result<Self, String> {
        let mut o = Self { idmap: None, user: None, shift: 0.15, from: 0.0, context: 4, next: 5, all: false, json: None };
        for (k, v) in flags {
            let num = |what: &str| format!("--{k}: {what}");
            match k.as_str() {
                "idmap" => o.idmap = Some(v.into()),
                "user" => o.user = Some(v.parse().map_err(|_| num("a SteamID"))?),
                "shift" => o.shift = v.parse().map_err(|_| num("seconds"))?,
                "from" => o.from = v.parse().map_err(|_| num("seconds"))?,
                "context" => o.context = v.parse().map_err(|_| num("a count"))?,
                "next" => o.next = v.parse().map_err(|_| num("a count"))?,
                "all" => o.all = true,
                "json" => o.json = Some(v.into()),
                _ => return Err(format!("unknown flag --{k}; {USAGE}")),
            }
        }
        Ok(o)
    }
}

/// Vanilla's value `a` equals ours' `b`: identical, or a number that is vanilla's net id for ours'.
pub fn same(a: &Value, b: &Value, id: &dyn Fn(u64) -> Option<u64>) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x == y || x.as_u64().and_then(id).is_some_and(|o| Some(o) == y.as_u64()),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q, id)),
        _ => a == b,
    }
}

/// idmap.json's `net` table; an unmapped id is its own (`identity_for_loaded`, no start save at hand).
fn net_ids(path: &Path) -> Result<HashMap<u64, u64>, String> {
    #[derive(serde::Deserialize)]
    struct F {
        net: HashMap<String, u64>,
    }
    let s = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let f: F = serde_json::from_str(&s).map_err(|e| format!("{}: {e}", path.display()))?;
    f.net.into_iter().map(|(k, v)| k.parse().map(|k| (k, v)).map_err(|e| format!("{}: id {k}: {e}", path.display()))).collect()
}

/// Prints the report; true when no call differs.
pub fn run(vp: &Path, op: &Path, o: &Opts) -> Result<bool, String> {
    let idmap = o.idmap.clone().unwrap_or_else(|| op.with_file_name("idmap.json"));
    let net = if idmap.is_file() { net_ids(&idmap)? } else { HashMap::new() };
    let starts = load::starts(vp);
    let armed = fns_json::armed(op);
    let mut v = load::load(vp, load::Which::Vanilla, &starts, armed.as_ref())?;
    fns_json::drop_inlined(&mut v, &fns_json::inlines(op));
    if v.frames.is_empty() {
        return Err(format!("{}: no frame-stamped records ({} without): capture with `replay calldiff gen` probes (`frame = true`)", vp.display(), v.unstamped));
    }
    let mut keys: Vec<f32> = starts.values().copied().chain(v.frames.keys().map(|k| f32::from_bits(*k))).collect();
    keys.sort_by(f32::total_cmp);
    keys.dedup();
    let mut ours = load::fold(load::load(op, load::Which::Ours, &starts, None)?, &keys);
    if ours.frames.is_empty() {
        return Err(format!("{}: no records inside the window ({} outside): replay with --server \"+rsf.trace <gen file>\"", op.display(), ours.unstamped));
    }
    let fns: HashSet<String> = match &armed {
        Some(a) => a.iter().filter(|f| v.fns.contains(*f) || ours.fns.contains(*f)).cloned().collect(),
        None => v.fns.intersection(&ours.fns).cloned().collect(),
    };
    let mut unported: Vec<String> = v.fns.iter().filter(|f| !fns.contains(*f)).cloned().collect();
    unported.sort();
    let head = report::Head { vanilla: vp.to_path_buf(), ours: op.to_path_buf(), armed: armed.is_some(), fns: fns.len(), unported, v_capped: v.capped };
    if let Some(u) = o.user {
        let mine: HashSet<u64> = load::for_user(&mut v, u, &HashSet::new()).into_iter().map(|e| net.get(&e).copied().unwrap_or(e)).collect();
        load::for_user(&mut ours, u, &mine);
    }
    let get = |x: u64| Some(net.get(&x).copied().unwrap_or(x));
    let res = align::align(align::frames(v, ours, &fns), &get, o.shift);
    let same = report::print(&head, &res, o);
    if let Some(j) = &o.json {
        let s = serde_json::to_string_pretty(&report::json(&res, o)).unwrap_or_default();
        std::fs::write(j, s).map_err(|e| format!("{}: {e}", j.display()))?;
    }
    Ok(same)
}
