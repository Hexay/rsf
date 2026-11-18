//! `replay statediff --watch`: vanilla's and ours' per-frame `watch.jsonl` (docs/net/REPLAY.md
//! § Watch), paired by frame, diffed per entity and field with statediff's leaves and allow-list.
//!
//! ```text
//! replay statediff --watch <vanilla watch.jsonl | dir> <ours watch.jsonl | dir>
//!     [--by t|frame] [--tol S] [--offset N] [--idmap F] [--allow F] [--schema F] [--names F]
//!     [--top N] [--json F] [--skip <path prefix,…>] [--around N [--ent <vanilla id>] [--field <path>]]
//! ```
//! `--by t` (default): each vanilla frame pairs with ours' last frame at or before its `Time.time`,
//! at most `--tol` (0.05 s) earlier. `--by frame`: ours' frame = vanilla's + `--offset`.
//! `--idmap`: default the replay's `idmap.json` beside ours' file; else ids are their own.

mod load;
mod report;
#[cfg(test)]
mod tests;

use std::fmt::Write as _;
use std::path::Path;

use capdiff::names::Names;

use super::allow::Allow;
use super::ids::IdMap;
use super::tree::{DEFAULT_SCHEMA, Schema, Val};
use crate::regress::flag;
use load::Frame;
use report::Ctx;

type Flags = [(String, String)];

pub enum By {
    Time(f32),
    Frame(i64),
}

/// Index pairs (vanilla, ours), in vanilla's frame order.
pub fn pair(van: &[Frame], ours: &[Frame], by: &By) -> Vec<(usize, usize)> {
    van.iter()
        .enumerate()
        .filter_map(|(i, v)| match *by {
            By::Frame(off) => ours.binary_search_by_key(&(v.f + off), |o| o.f).ok().map(|j| (i, j)),
            By::Time(tol) => {
                let n = ours.partition_point(|o| o.tt <= v.tt);
                n.checked_sub(1).filter(|&j| v.tt - ours[j].tt <= tol).map(|j| (i, j))
            }
        })
        .collect()
}

fn by(flags: &Flags) -> Result<By, String> {
    let num = |k: &str, d: &str| flag(flags, k).unwrap_or(d).to_owned();
    match flag(flags, "by").unwrap_or("t") {
        "t" => num("tol", "0.05").parse().map(By::Time).map_err(|e| format!("--tol: {e}")),
        "frame" => num("offset", "0").parse().map(By::Frame).map_err(|e| format!("--offset: {e}")),
        other => Err(format!("--by {other}: want t or frame")),
    }
}

/// `--around N`: the field's series on both sides over ±N paired frames of its first difference.
fn around(c: &Ctx, van: &[Frame], ours: &[Frame], pairs: &[(usize, usize)], r: &report::Report, flags: &Flags) -> Result<String, String> {
    let n: usize = flag(flags, "around").unwrap_or("0").parse().map_err(|e| format!("--around: {e}"))?;
    let ent = match flag(flags, "ent") {
        Some(e) => e.parse().map_err(|e| format!("--ent: {e}"))?,
        None => r.first.as_ref().map_or(0, |h| h.vanilla_id),
    };
    let first = r.entities.iter().find(|e| e.first.vanilla_id == ent).map(|e| e.first.path.clone());
    let Some(path) = flag(flags, "field").map(str::to_owned).or(first) else {
        return Ok(format!("-- around: entity {ent} never differs; pass --field\n"));
    };
    let oid = c.ids.get(super::tree::IdKind::Net, ent).unwrap_or(ent);
    let get = |k: usize| {
        let (i, j) = pairs[k];
        let v = van[i].ents.get(&ent).map(|e| e.leaves.get(&path));
        (v, ours[j].ents.get(&oid).and_then(|e| e.leaves.get(&path)))
    };
    let at = (0..pairs.len()).find(|&k| matches!(get(k), (Some(v), o) if v != o)).unwrap_or(0);
    let mut s = format!("-- {ent} {path} around f{}\n", pairs.get(at).map_or(0, |&(i, _)| van[i].f));
    let show = |l: Option<&Val>| l.map_or("-".to_owned(), Val::show);
    let from = at.saturating_sub(n);
    for (k, &(i, j)) in pairs.iter().enumerate().skip(from).take(at + n + 1 - from) {
        let (Some(v), o) = get(k) else { continue };
        let mark = if v == o { ' ' } else { '!' };
        _ = writeln!(s, "{mark} f{}/{} tt {:.4}  vanilla {}  ours {}", van[i].f, ours[j].f, van[i].tt, show(v), show(o));
    }
    Ok(s)
}

/// Whether nothing differs.
pub fn run(pos: &[String], flags: &Flags) -> Result<bool, String> {
    let [v, o] = pos else { return Err("--watch wants <vanilla> <ours>".into()) };
    let schema = Schema::load(Path::new(flag(flags, "schema").unwrap_or(DEFAULT_SCHEMA)))?;
    let (vp, op) = (Path::new(v), load::resolve(Path::new(o)));
    let (van, ours) = (load::load(vp, &schema)?, load::load(&op, &schema)?);
    let beside = op.with_file_name(super::IDMAP);
    let ids = match flag(flags, "idmap").map(Path::new).or_else(|| beside.exists().then_some(beside.as_path())) {
        Some(p) => IdMap::load(p, None)?,
        None => IdMap::identity(None),
    };
    let allow = Allow::load(Path::new(flag(flags, "allow").unwrap_or(super::ALLOW)))?;
    let default_names = format!("{}/stringpool.json", rsf_server::config::DEFAULT_TRUTH);
    let names = Names::load(flag(flags, "names").unwrap_or(&default_names))?;
    let name = |p: u32| crate::events::short(&names.get(p)).to_owned();
    let skip = flag(flags, "skip").map_or_else(Vec::new, |s| s.split(',').map(str::to_owned).collect());
    let c = Ctx { ids: &ids, allow: &allow, name: &name, skip };
    let pairs = pair(&van, &ours, &by(flags)?);
    let r = report::report(&c, &van, &ours, &pairs);
    let top = flag(flags, "top").unwrap_or("20").parse().map_err(|e| format!("--top: {e}"))?;
    print!("{}", r.text(top));
    if flag(flags, "around").is_some() {
        print!("{}", around(&c, &van, &ours, &pairs, &r, flags)?);
    }
    if let Some(j) = flag(flags, "json") {
        crate::write(Path::new(j), &serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?)?;
    }
    Ok(r.first.is_none() && r.statics.is_empty())
}
