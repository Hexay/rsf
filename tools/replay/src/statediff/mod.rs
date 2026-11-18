//! End-of-window world-state diff: vanilla's save against ours, entity by entity, field by field
//! (docs/net/REPLAY.md § World-state diff).
//!
//! ```text
//! replay statediff <vanilla.sav> <ours.sav> [--idmap F] [--start <window.sav>] [--allow F] [--json F]
//!                  [--schema F] [--names F] [--top N] [--show <vanilla id | group | ours:<id>>] [--report F]
//! replay statediff <vanilla.sav> --roundtrip [--map F] [--server "+k v …"] [--out DIR] [...]
//! replay statediff --watch <vanilla watch.jsonl> <ours watch.jsonl> [...]   # per frame (`watch/`)
//! ```
//! `--roundtrip`: ours = our load of `<vanilla.sav>` saved at once, against `<vanilla.sav>` with
//! vanilla's own `Load(fromDisk)` flag resets (the identity check, `roundtrip`).
//! `--report <report.json>`: rewrite that replay report's state + `state:` triage rows (`rejudge`).
//! Exit 0 when nothing differs (allow-listed aside), 1 otherwise, 2 on bad input.

mod allow;
mod diff;
mod ids;
mod rejudge;
mod roundtrip;
#[cfg(test)]
mod tests;
mod tree;
mod watch;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use capdiff::names::Names;
use rsf_proto::Message;
use rsf_server::config::DEFAULT_TRUTH;

pub use diff::{Group, Report, example};
use ids::{IdMap, Loaded, Record};
use tree::{DEFAULT_SCHEMA, ENTITY, Schema};

use crate::regress::{flag, parse_flags};

pub const ALLOW: &str = "data/statediff-allow.toml";
/// Vanilla's save at the window's end, beside the window's start save.
pub const VANILLA_END: &str = "window.end.sav";
/// Ours at the same point, and the id map, in the replay's output.
pub const OURS_END: &str = "ours.end.sav";
pub const IDMAP: &str = "idmap.json";
const TOP: usize = 20;

pub struct Inputs<'a> {
    pub vanilla: &'a Path,
    pub ours: &'a Path,
    pub idmap: Option<&'a Path>,
    /// The window's start save: ids in it are the loaded ones (identity-mapped).
    pub start: Option<&'a Path>,
    pub allow: &'a Path,
    pub schema: &'a Path,
    pub names: &'a Names,
    /// `--show <vanilla net id | group name>`: print records beside their pairs (`diff::show`).
    pub show: Option<&'a str>,
}

fn records(schema: &Schema, path: &Path) -> Result<Vec<Record>, String> {
    let sav = rsf_server::world::sav::load(path).map_err(|e| e.to_string())?;
    sav.entities
        .iter()
        .map(|e| {
            let bytes = e.to_bytes().map_err(|err| format!("{}: {err}", path.display()))?;
            let n = e.base_networkable.as_deref();
            Ok(Record {
                uid: n.map_or(0, |n| n.uid.0),
                prefab: n.map_or(0, |n| n.prefab_id),
                leaves: schema.leaves(ENTITY, &bytes).map_err(|err| format!("{}: {err}", path.display()))?,
            })
        })
        .collect()
}

pub fn compare(i: &Inputs) -> Result<Report, String> {
    let schema = Schema::load(i.schema)?;
    let allow = allow::Allow::load(i.allow)?;
    let loaded = i.start.map(|p| records(&schema, p).map(|r| Loaded::of(&r))).transpose()?;
    let ids = match i.idmap {
        Some(p) => IdMap::load(p, loaded)?,
        None => IdMap::identity(loaded),
    };
    let (van, ours) = (records(&schema, i.vanilla)?, records(&schema, i.ours)?);
    let name = |p: u32| crate::events::short(&i.names.get(p)).to_owned();
    if let Some(what) = i.show {
        print!("{}", diff::show(&van, &ours, &ids, &name, what));
    }
    Ok(diff::report(&van, &ours, &ids, &allow, &name))
}

/// The replay report's `== state` section, when the window's end saves exist.
pub fn section(start: &Path, out: &Path, names: &Names, text: &mut String) -> Result<Option<Report>, String> {
    let (vanilla, ours, idmap) = (start.with_file_name(VANILLA_END), out.join(OURS_END), out.join(IDMAP));
    if !vanilla.exists() || !ours.exists() {
        return Ok(None);
    }
    let inputs = Inputs {
        vanilla: &vanilla,
        ours: &ours,
        idmap: idmap.exists().then_some(idmap.as_path()),
        start: Some(start),
        allow: Path::new(ALLOW),
        schema: Path::new(DEFAULT_SCHEMA),
        names,
        show: None,
    };
    let r = compare(&inputs)?;
    text.push_str(&r.text(TOP));
    Ok(Some(r))
}

pub fn main(args: &[String]) -> ExitCode {
    match run(args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("statediff: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<bool, String> {
    let (pos, flags) = parse_flags(args, &["roundtrip", "watch"])?;
    if flag(&flags, "watch").is_some() {
        return watch::run(&pos, &flags);
    }
    let get = |k: &str| flag(&flags, k);
    let path = |k: &str| get(k).map(PathBuf::from);
    let vanilla = PathBuf::from(pos.first().ok_or("usage: see tools/replay/src/statediff/mod.rs")?);
    let (vanilla, ours) = match (pos.get(1), get("roundtrip")) {
        (Some(o), None) => (vanilla, PathBuf::from(o)),
        (None, Some(_)) => roundtrip::save(&vanilla, get("map"), get("server"), &path("out").unwrap_or_else(|| "out/statediff/roundtrip".into()))?,
        _ => return Err("give <ours.sav> or --roundtrip".into()),
    };
    let default_names = format!("{DEFAULT_TRUTH}/stringpool.json");
    let names = Names::load(get("names").unwrap_or(&default_names))?;
    let (idmap, start) = (path("idmap"), path("start"));
    let inputs = Inputs {
        vanilla: &vanilla,
        ours: &ours,
        idmap: idmap.as_deref(),
        start: start.as_deref(),
        allow: Path::new(get("allow").unwrap_or(ALLOW)),
        schema: Path::new(get("schema").unwrap_or(DEFAULT_SCHEMA)),
        names: &names,
        show: get("show"),
    };
    let r = compare(&inputs)?;
    let top = get("top").map_or(Ok(TOP), str::parse).map_err(|e| format!("--top: {e}"))?;
    print!("{}", r.text(top));
    if let Some(j) = get("json") {
        crate::write(Path::new(j), &serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?)?;
    }
    if let Some(p) = get("report") {
        rejudge::rewrite(Path::new(p), &r)?;
    }
    Ok(r.totals.differences == 0)
}
