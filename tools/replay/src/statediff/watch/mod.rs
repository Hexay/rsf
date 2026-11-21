//! `replay statediff --watch`: vanilla's and ours' per-frame `watch.jsonl` (docs/net/replay/STATEDIFF.md
//! § Watch), paired by frame, diffed per entity and field with statediff's leaves and allow-list.
//!
//! ```text
//! replay statediff --watch <vanilla watch.jsonl | dir> <ours watch.jsonl | dir>
//!     [--by t|vt|frame] [--tol S] [--offset N] [--idmap F] [--ab] [--allow F] [--schema F] [--names F]
//!     [--top N] [--json F] [--skip <path prefix,…>]
//!     [--around N | --series all|diff [--max N]] [--ent <vanilla id>] [--field <path> | --static <path>]
//! ```
//! `--by t` (default): each vanilla frame pairs with ours' last frame at or before its `Time.time`,
//! at most `--tol` (0.05 s) earlier. `--by frame`: ours' frame = vanilla's + `--offset`.
//! `--idmap`: default the replay's `idmap.json` beside ours' file; else ids are their own.
//! `--ab`: two of ours' run dirs (super::ab_ids).

mod load;
mod report;
mod series;
#[cfg(test)]
mod tests;

use std::path::Path;

use capdiff::names::Names;

use super::allow::Allow;
use super::ids::IdMap;
use super::tree::{DEFAULT_SCHEMA, Schema};
use crate::regress::flag;
use load::Frame;
pub use report::Hit;
use report::Ctx;

type Flags = [(String, String)];

pub enum By {
    Time(f32),
    /// As `Time`, on ours' `vt` stamps (vanilla's clock; frames held before the opening never
    /// pair). Ours without any `vt` (an older binary): `Time`.
    Vt(f32),
    Frame(i64),
}

/// Index pairs (vanilla, ours), in vanilla's frame order.
pub fn pair(van: &[Frame], ours: &[Frame], by: &By) -> Vec<(usize, usize)> {
    let at_or_before = |key: &dyn Fn(&Frame) -> f32, t: f32, tol: f32| {
        let n = ours.partition_point(|o| key(o) <= t);
        n.checked_sub(1).filter(|&j| t - key(&ours[j]) <= tol)
    };
    let vt = |o: &Frame| o.vt.unwrap_or(f32::NEG_INFINITY);
    let has_vt = ours.iter().any(|o| o.vt.is_some());
    van.iter()
        .enumerate()
        .filter_map(|(i, v)| match *by {
            By::Frame(off) => ours.binary_search_by_key(&(v.f + off), |o| o.f).ok().map(|j| (i, j)),
            By::Vt(tol) if has_vt => at_or_before(&vt, v.tt, tol).map(|j| (i, j)),
            By::Time(tol) | By::Vt(tol) => at_or_before(&|o| o.tt, v.tt, tol).map(|j| (i, j)),
        })
        .collect()
}

fn by(flags: &Flags) -> Result<By, String> {
    let num = |k: &str, d: &str| flag(flags, k).unwrap_or(d).to_owned();
    let tol = || num("tol", "0.05").parse().map_err(|e| format!("--tol: {e}"));
    match flag(flags, "by").unwrap_or("t") {
        "t" => tol().map(By::Time),
        "vt" => tol().map(By::Vt),
        "frame" => num("offset", "0").parse().map(By::Frame).map_err(|e| format!("--offset: {e}")),
        other => Err(format!("--by {other}: want t, vt or frame")),
    }
}

/// Both sides loaded and paired.
struct Opened {
    van: Vec<Frame>,
    ours: Vec<Frame>,
    ids: IdMap,
    allow: Allow,
    names: Names,
    pairs: Vec<(usize, usize)>,
}

/// `flags`: `--idmap`, `--ab`, `--schema`, `--allow`, `--names`.
fn open(v: &Path, o: &Path, by: &By, flags: &Flags) -> Result<Opened, String> {
    let schema = Schema::load(Path::new(flag(flags, "schema").unwrap_or(DEFAULT_SCHEMA)))?;
    let op = load::resolve(o);
    let (van, ours) = (load::load(v, &schema)?, load::load(&op, &schema)?);
    let beside = op.with_file_name(super::IDMAP);
    let ids = match flag(flags, "idmap").map(Path::new).or_else(|| beside.exists().then_some(beside.as_path())) {
        _ if flag(flags, "ab").is_some() => super::ab_ids(&load::resolve(v).with_file_name(""), &op.with_file_name(""))?,
        Some(p) => IdMap::load(p, None)?,
        None => IdMap::identity(None),
    };
    let allow = Allow::load(Path::new(flag(flags, "allow").unwrap_or(super::ALLOW)))?;
    let names = match flag(flags, "names") {
        Some(n) => Names::load(n)?,
        None => Names::load(&format!("{}/stringpool.json", rsf_server::config::DEFAULT_TRUTH)).unwrap_or_default(),
    };
    let pairs = pair(&van, &ours, by);
    Ok(Opened { van, ours, ids, allow, names, pairs })
}

impl Opened {
    fn report(&self, skip: Vec<String>) -> report::Report {
        let name = |p: u32| crate::events::short(&self.names.get(p)).to_owned();
        report::report(&Ctx { ids: &self.ids, allow: &self.allow, name: &name, skip }, &self.van, &self.ours, &self.pairs)
    }
}

/// `replay firstdiv`'s watch stream: the first differing entity field (context: its other paths
/// that frame and the next entities' firsts) and the first differing frame of each static.
/// `ab`: two of ours' runs (ids through both maps).
pub fn firsts(v: &Path, o: &Path, by: &By, ab: bool) -> Result<Vec<(Hit, Vec<String>)>, String> {
    let flags: Vec<(String, String)> = if ab { vec![("ab".into(), String::new())] } else { Vec::new() };
    let r = open(v, o, by, &flags)?.report(Vec::new());
    let mut out = Vec::new();
    if let Some(h) = r.first.clone() {
        let mut ctx: Vec<String> = r.entities.iter().take(1).flat_map(|e| e.also.iter().take(4).map(|p| format!("also {p}"))).collect();
        ctx.extend(r.entities.iter().skip(1).take(4).map(|e| format!("then {}", report::line(&e.first))));
        out.push((h, ctx));
    }
    for s in r.statics {
        let note = format!("{} frames differ (statediff --watch --static {} --series diff)", s.frames, s.path.trim_start_matches(load::FIELD));
        out.push((s.first, vec![note]));
    }
    Ok(out)
}

/// Whether nothing differs.
pub fn run(pos: &[String], flags: &Flags) -> Result<bool, String> {
    let [v, o] = pos else { return Err("--watch wants <vanilla> <ours>".into()) };
    let w = open(Path::new(v), Path::new(o), &by(flags)?, flags)?;
    let skip = flag(flags, "skip").map_or_else(Vec::new, |s| s.split(',').map(str::to_owned).collect());
    let r = w.report(skip);
    let top = flag(flags, "top").unwrap_or("20").parse().map_err(|e| format!("--top: {e}"))?;
    print!("{}", r.text(top));
    if let Some(mode) = series::mode(flags)? {
        let max = flag(flags, "max").map_or(Ok(series::MAX), str::parse).map_err(|e| format!("--max: {e}"))?;
        match series::target(&r, &w.ids, flags)? {
            Ok(t) => print!("{}", series::render(&t, &mode, max, &w.ids, &w.van, &w.ours, &w.pairs)),
            Err(note) => println!("-- series: {note}"),
        }
    }
    if let Some(j) = flag(flags, "json") {
        crate::write(Path::new(j), &serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?)?;
    }
    Ok(r.first.is_none() && r.statics.is_empty())
}
