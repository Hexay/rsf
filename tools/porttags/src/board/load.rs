//! A run's records against the vectors its sets hold. The files say what should have run; a vector no complete
//! set of legs answers for is unknown, whatever the other logs say.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::BufRead as _;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::cause;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Out {
    /// No harness has a body, or none can call it.
    NoBody,
    Skip,
    /// It ran, but vanilla's record is in doubt (data/vectors/untrusted.tsv): neither a pass nor a fail.
    Untrusted,
    Pass,
    /// Died, hung, unreadable, or no record and a leg is missing.
    Unknown,
    /// It differed, on a bench missing recorded state: ours or the bench.
    Unbuilt,
    Fail,
}

/// One vector on one side: the strongest of its legs' outcomes.
#[derive(Debug, Clone)]
pub struct Rec {
    pub out: Out,
    pub leg: String,
    pub cause: String,
    pub text: String,
    /// Passes: proving values, vanilla's return when the two-outcome rule reads it, and why it proves nothing.
    pub paired: u64,
    pub ret: Value,
    pub weak: String,
}

/// `<set>/<rel>/<fn>.jsonl` → src → its record.
pub type Records = BTreeMap<String, BTreeMap<String, Rec>>;

#[derive(Default)]
pub struct Side {
    /// Complete legs / all legs of the side.
    pub missing: Vec<String>,
    pub legs: usize,
    pub recs: Records,
}

pub struct Run {
    pub dir: PathBuf,
    pub meta: Value,
    pub sha: String,
    /// Vectors per file key, counted from the files.
    pub files: BTreeMap<String, usize>,
    pub hand: Side,
    pub emit: Side,
}

fn read(p: &Path) -> Result<String, String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

pub fn run(dir: &str) -> Result<Run, String> {
    let dir = PathBuf::from(dir);
    let meta: Value = serde_json::from_str(&read(&dir.join("run.json"))?).map_err(|e| format!("{}/run.json: {e}", dir.display()))?;
    let only = dir.join("only");
    let mut files = count(&meta["sets"])?;
    if meta["only"].is_string() {
        files = selected(&read(&only)?, &files);
    }
    let mut r = Run { sha: meta["sha"].as_str().unwrap_or("HEAD").to_owned(), hand: Side::default(), emit: Side::default(), files, meta, dir };
    for (leg, side) in r.meta["legs"].as_object().cloned().unwrap_or_default() {
        let s = if side == "emit" { &mut r.emit } else { &mut r.hand };
        s.legs += 1;
        if let Err(why) = records(&r.dir.join(format!("{leg}.jsonl")), &leg, &r.files, &mut s.recs) {
            s.missing.push(format!("{leg} ({why})"));
        }
    }
    Ok(r)
}

/// What an RSF_BOARD_ONLY list picks of `all` (src `*`: the whole file).
fn selected(only: &str, all: &BTreeMap<String, usize>) -> BTreeMap<String, usize> {
    let mut m: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for (k, s) in only.lines().filter_map(|l| l.split_once('\t')) {
        m.entry(k.to_owned()).or_default().insert(s);
    }
    m.into_iter().map(|(k, s)| (if s.contains("*") { all.get(&k).copied().unwrap_or(1) } else { s.len() }, k)).map(|(n, k)| (k, n)).collect()
}

/// Non-blank lines of every `.jsonl` of the sets.
fn count(sets: &Value) -> Result<BTreeMap<String, usize>, String> {
    let mut m = BTreeMap::new();
    for (name, dir) in sets.as_object().into_iter().flatten() {
        let dir = Path::new(dir.as_str().unwrap_or_default());
        for p in rsf_vectors::run::jsonl_files(dir)? {
            let f = std::fs::File::open(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            let n = std::io::BufReader::new(f).split(b'\n').filter(|l| l.as_ref().is_ok_and(|l| !l.trim_ascii().is_empty())).count();
            m.insert(format!("{name}/{}", p.strip_prefix(dir).unwrap_or(&p).display()), n);
        }
    }
    Ok(m)
}

/// Adds a leg's records; `Err` = why the leg doesn't count as complete (its records still stand).
fn records(path: &Path, leg: &str, files: &BTreeMap<String, usize>, into: &mut Records) -> Result<(), String> {
    let f = std::fs::File::open(path).map_err(|_| "no records".to_owned())?;
    let (mut n, mut end) = (0, None);
    for line in std::io::BufReader::new(f).lines() {
        let Ok(v) = line.map_err(|e| e.to_string()).and_then(|l| serde_json::from_str::<Value>(&l).map_err(|e| e.to_string())) else { continue };
        if v.get("end").is_some() {
            end = Some(v);
            continue;
        }
        n += 1;
        let (Some(k), Some(s)) = (v["k"].as_str(), v["s"].as_str()) else { return Err("a record without a vector".into()) };
        let r = rec(leg, fn_of(k), &v);
        let slot = into.entry(k.to_owned()).or_default();
        match slot.get(s) {
            // of two passes the proving one
            Some(old) if (old.out, old.paired > 0) >= (r.out, r.paired > 0) => {}
            _ => {
                slot.insert(s.to_owned(), r);
            }
        }
    }
    let end = end.ok_or("didn't finish")?;
    if end["end"].as_u64() != Some(n) {
        return Err(format!("{n} records, it wrote {}", end["end"]));
    }
    let ran: HashMap<&str, u64> = end["files"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.as_str(), v.as_u64()?))).collect();
    match files.iter().find(|(k, n)| ran.get(k.as_str()).copied().unwrap_or(0) != **n as u64) {
        Some((k, n)) => Err(format!("ran {} of {n} vectors of {k}", ran.get(k.as_str()).copied().unwrap_or(0))),
        None => Ok(()),
    }
}

/// `<set>/<rel>/<fn>.jsonl` → fn.
pub fn fn_of(key: &str) -> &str {
    let f = key.rsplit('/').next().unwrap_or(key);
    f.strip_suffix(".jsonl").unwrap_or(f)
}

fn rec(leg: &str, f: &str, v: &Value) -> Rec {
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
    let w = s("w");
    let (out, cause) = match v["o"].as_str() {
        Some("pass" | "fail" | "failu") if v["u"] == true => (Out::Untrusted, "untrusted record".to_owned()),
        Some("pass") => (Out::Pass, String::new()),
        Some("fail") if let Some(c) = cause::gap(&w) => (Out::Skip, c),
        Some("fail") => (Out::Fail, cause::fail(f, &w)),
        Some("failu") => (Out::Unbuilt, cause::unbuilt(&w)),
        Some("skip") if rsf_vectors::run::UNPORTED.iter().any(|u| w.starts_with(u)) => (Out::NoBody, cause::skip(&w)),
        Some("skip") => (Out::Skip, cause::skip(&w)),
        Some("crash") => (Out::Unknown, format!("died or hung: {f}")),
        _ => (Out::Unknown, format!("unreadable record: {leg}")),
    };
    Rec { out, leg: leg.to_owned(), cause, text: w, paired: v["p"].as_u64().unwrap_or(0), ret: v["r"].clone(), weak: s("n") }
}

/// Fns the run's sets hold a vector of.
pub fn fns(r: &Run) -> BTreeSet<&str> {
    r.files.keys().map(|k| fn_of(k)).collect()
}
