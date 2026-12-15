//! The first call where ours and vanilla part, frame by frame: vanilla's `probe.jsonl` captured
//! with a `replay calldiff gen` file (`frame = true`), ours' `trace.jsonl` from the replay of
//! that window (`+rsf.trace` of the same file). docs/net/REPLAY.md § Which tool.
//!
//! An engine-free crate so iterating on the analysis builds only it: `cargo run -p calldiff --
//! <probe.jsonl> <trace.jsonl> …`; `replay calldiff` resolves entries and run dirs, then calls [`run`].
//!
//! Both files stream (multi-GB det captures): pass 1 [`scan`]s each side whole, pass 2 pairs
//! frame by frame and keeps only tallies ([`pass::summarize`]), pass 3 re-reads up to the pick.
//! Memory is one frame plus the `--shift` window.

mod align;
mod det;
mod fmt;
mod fns_json;
mod keying;
mod load;
mod pass;
mod records;
mod report;
mod scan;
mod site;
mod stepdiff;
mod stream;
mod structural;
#[cfg(test)]
mod tests;
mod window;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

pub const USAGE: &str = "[--idmap F] [--user SteamID] [--shift 0.15] [--from S] [--context 4] [--next 5] [--all] [--json F] [--build B]";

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
    /// The decompile the report points into (`out/decomp/<build>`); default the newest there.
    pub build: Option<String>,
}

impl Opts {
    /// From `--key value` pairs (`all` a switch); unknown keys are an error.
    pub fn parse(flags: &[(String, String)]) -> Result<Self, String> {
        let mut o = Self { idmap: None, user: None, shift: 0.15, from: 0.0, context: 4, next: 5, all: false, json: None, build: None };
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
                "build" => o.build = Some(v.clone()),
                _ => return Err(format!("unknown flag --{k}; {USAGE}")),
            }
        }
        Ok(o)
    }
}

/// The tap's marker for a value it couldn't record (docs/net/PROBES.md § Record).
pub fn unrecorded(v: &Value) -> bool {
    v.get("$unrecorded").is_some()
}

/// Vanilla's value `a` equals ours' `b`: identical, a number that is vanilla's net id for ours', or one side unrecorded.
pub fn same(a: &Value, b: &Value, id: &dyn Fn(u64) -> Option<u64>) -> bool {
    match (a, b) {
        _ if unrecorded(a) || unrecorded(b) => true,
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
    run_with(vp, op, o, &net, &keying::TimeKeys { starts: &starts })
}

/// A det run (det.jsonl beside `vp`): frames by index, vanilla's net ids on both sides, no moves
/// (`det.rs`); `Ok(None)` when `vp` isn't one.
pub fn run_det(vp: &Path, op: &Path, o: &Opts) -> Result<Option<bool>, String> {
    let Some(start) = det::start(vp) else { return Ok(None) };
    let o = Opts { shift: 0.0, ..o.clone() };
    run_with(vp, op, &o, &HashMap::new(), &det::DetKeys { start }).map(Some)
}

/// [`run`] pairing frames on `keys`' keys.
fn run_with(vp: &Path, op: &Path, o: &Opts, net: &HashMap<u64, u64>, keys: &dyn keying::Keying) -> Result<bool, String> {
    let armed = fns_json::armed(op);
    let inlines = fns_json::inlines(op);
    let sc = scan::scan(vp, op, keys, o.user, armed.as_ref())?;
    let Some(vspan) = sc.vspan else {
        return Err(format!("{}: no frame-stamped records ({} without): capture with `replay calldiff gen` probes (`frame = true`)", vp.display(), sc.v_unstamped));
    };
    let Some(ospan) = sc.ospan else {
        return Err(format!("{}: no records inside the window ({} outside): replay with --server \"+rsf.trace <gen file>\"", op.display(), sc.o_unstamped));
    };
    let fns: HashSet<String> = match &armed {
        Some(a) => a.iter().filter(|f| sc.vfns.contains(*f) || sc.ofns.contains(*f)).cloned().collect(),
        None => sc.vfns.intersection(&sc.ofns).cloned().collect(),
    };
    let mut unported: Vec<String> = sc.vfns.iter().filter(|f| !fns.contains(*f)).cloned().collect();
    unported.sort();
    let get = |x: u64| Some(net.get(&x).copied().unwrap_or(x));
    let o_ents: HashSet<u64> = sc.o_user_ents.iter().copied().chain(sc.v_user_ents.iter().map(|e| net.get(e).copied().unwrap_or(*e))).collect();
    let prep = stream::Prep { armed: armed.as_ref(), fns: &fns, inlines: &inlines, user: o.user.map(|u| (u, &sc.v_user_ents, &o_ents)) };
    let cx = pass::Ctx { ids: &get, blind: &sc.blind, shift: o.shift, span: (vspan.0.max(ospan.0), vspan.1.min(ospan.1)) };
    let sum = pass::summarize(&mut stream::join(vp, op, keys, &sc.vkeys, &prep)?, &cx)?;
    let skip = structural::skip(&sum.rows, sum.frames, &sum.strays, o.all);
    // blind is judged over the whole capture; list only fns the compared frames call
    let called: HashSet<&str> = sum.rows.iter().map(|r| r.f.as_str()).collect();
    let mut blind: Vec<String> = sc.blind.iter().filter(|(f, _)| called.contains(f.as_str())).map(|(f, k)| format!("{f}.{k}")).collect();
    blind.sort();
    let head = report::Head { vanilla: vp.to_path_buf(), ours: op.to_path_buf(), armed: armed.is_some(), fns: fns.len(), unported, v_capped: sc.v_capped, blind, record: op.with_file_name("calldiff.first.json") };
    let pick = pass::pick(&mut stream::join(vp, op, keys, &sc.vkeys, &prep)?, &cx, &skip, o.from, o.next)?;
    let same = report::print(&head, &sum, &skip, pick.as_ref(), o);
    match &pick {
        Some(pk) => {
            let r = stepdiff::record(vp, op, o.build.as_deref(), &pk.p, &pk.k);
            std::fs::write(&head.record, serde_json::to_string_pretty(&r).unwrap_or_default()).map_err(|e| format!("{}: {e}", head.record.display()))?;
        }
        // a stale record would name a divergence this run no longer has
        None => _ = std::fs::remove_file(&head.record),
    }
    if let Some(j) = &o.json {
        let s = serde_json::to_string_pretty(&report::json(&head, &sum, &skip, pick.as_ref(), o)).unwrap_or_default();
        std::fs::write(j, s).map_err(|e| format!("{}: {e}", j.display()))?;
    }
    Ok(same)
}
