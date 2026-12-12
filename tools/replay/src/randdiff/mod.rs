//! `replay randdiff`: where two draw logs part (docs/net/replay/STREAMS.md § Draw log).
//!
//! ```text
//! replay randdiff <vanilla rand.jsonl | dir> <ours randlog.jsonl | replay out dir> [--pins F] [--tol S] [--json F]
//! replay randdiff <ours A randlog> <ours B randlog> [--json F]
//! replay randdiff <det-rand.jsonl | det run dir> <ours randlog> [--offset N] [--frames N] [--json F]
//! ```
//! The third form (`det.rs`): vanilla's frame-clock census against ours under `+rsf.lockstep`.
//! Vanilla against ours (`vanilla.rs`): per recorded site, ours' pinned calls against vanilla's,
//! the earliest that is missing, incomplete or at another time; plus the sites ours draws only
//! unpinned. Ours against ours (`ab.rs`): the first record where the runs part, the first
//! unpinned draw that differs, and per site how many of B's unpinned draws start from a state A
//! never had (per-site streams: only sites whose own draws changed should appear).
//! Exit 0 when nothing parts, 1 otherwise, 2 on bad input.

pub mod ab;
pub mod det;
#[cfg(test)]
mod tests;
pub mod vanilla;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde::Deserialize;

use crate::regress::{flag, parse_flags, rundir};

/// One line of rand.jsonl (vanilla: no `gen`) or of ours' randlog.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Rec {
    pub t: f64,
    pub site: String,
    #[serde(default)]
    pub depth: u32,
    pub s0: [u32; 4],
    pub s1: [u32; 4],
    #[serde(rename = "gen")]
    pub source: Option<String>,
    pub n: Option<u64>,
    pub i: Option<u64>,
    pub call: Option<usize>,
    pub frame: Option<u64>,
    pub at: Option<String>,
    pub stack: Option<Vec<String>>,
    pub sys: Option<String>,
    /// Lockstep's fill key when not the site (a DoTick jitter draw's invoke).
    pub key: Option<String>,
    /// Ours: the draw's scope tag (a Gen2 animal's net id, vanilla's `ent`; rsf-server `rand::log`).
    pub tag: Option<u64>,
}

impl Rec {
    pub fn source(&self) -> &str {
        self.source.as_deref().unwrap_or("vanilla")
    }

    /// `at` without its line: a one-line source shift between two builds is the same place.
    pub fn at_file(&self) -> Option<&str> {
        let at = self.at.as_deref()?;
        Some(at.rsplit_once(':').filter(|(_, l)| !l.is_empty() && l.bytes().all(|b| b.is_ascii_digit())).map_or(at, |(f, _)| f))
    }

    /// `at` and `sys`, for a report line.
    pub fn place(&self) -> String {
        let at = self.at.as_deref().unwrap_or("?");
        match self.sys.as_deref().filter(|s| !s.is_empty()) {
            Some(sys) => format!("{at} [{sys}]"),
            None => at.to_owned(),
        }
    }
}

/// A log: its records and its boot time (ours' header line; vanilla: the first record's).
pub struct Log {
    pub path: PathBuf,
    pub recs: Vec<Rec>,
    pub boot: f64,
    pub ours: bool,
}

/// `p` itself, or `randlog.jsonl` / `rand.jsonl` in it.
fn resolve(p: &Path) -> PathBuf {
    if p.is_dir() {
        for f in ["randlog.jsonl", "rand.jsonl"] {
            if p.join(f).exists() {
                return p.join(f);
            }
        }
    }
    p.to_owned()
}

pub fn load(p: &Path) -> Result<Log, String> {
    let path = resolve(p);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut recs = Vec::new();
    let mut header = None;
    for (n, line) in text.lines().enumerate() {
        if line.contains("\"randlog\"") {
            let v: serde_json::Value = serde_json::from_str(line).map_err(|e| format!("{}:{}: {e}", path.display(), n + 1))?;
            header = v["t"].as_f64();
        } else if line.contains("\"site\"") {
            let mut r = serde_json::from_str::<Rec>(line).map_err(|e| format!("{}:{}: {e}", path.display(), n + 1))?;
            r.site = rsf_server::rand::short_site(&r.site).to_owned();
            recs.push(r);
        }
    }
    let ours = header.is_some() || recs.iter().any(|r| r.source.is_some());
    let boot = header.or(recs.first().map(|r| r.t)).unwrap_or(0.0);
    Ok(Log { path, recs, boot, ours })
}

pub fn main(args: &[String]) -> ExitCode {
    match run(args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("randdiff: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<bool, String> {
    let (pos, flags) = parse_flags(args, &[])?;
    let pos = rundir::resolve_all(pos)?;
    let [a, b] = pos.as_slice() else {
        return Err("usage: replay randdiff <vanilla rand.jsonl | ours A> <ours randlog> [--pins F] [--tol S] [--json F]".into());
    };
    let det = Path::new(a).join("det-rand.jsonl");
    let det = if det.exists() { det } else { PathBuf::from(a) };
    if det.file_name().is_some_and(|n| n == "det-rand.jsonl") {
        let num = |k, d| flag(&flags, k).map_or(Ok(d), str::parse).map_err(|e| format!("--{k}: {e}"));
        let (text, json, clean) = det::diff(&det, &load(Path::new(b))?, num("offset", 1)?, num("frames", i64::MAX)?)?;
        print!("{text}");
        if let Some(p) = flag(&flags, "json") {
            crate::write(Path::new(p), &serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?)?;
        }
        return Ok(clean);
    }
    let (a, b) = (load(Path::new(a))?, load(Path::new(b))?);
    let (text, json, clean) = match (a.ours, b.ours) {
        (true, true) => ab::diff(&a, &b).render(),
        (false, true) => {
            let pins = flag(&flags, "pins").map(PathBuf::from).unwrap_or_else(|| b.path.with_file_name("pins.json"));
            let tol = flag(&flags, "tol").map_or(Ok(vanilla::TOL), str::parse).map_err(|e| format!("--tol: {e}"))?;
            vanilla::diff(&a, &b, &pins, tol)?.render()
        }
        _ => return Err("the second log must be ours (+rsf.randlog)".into()),
    };
    print!("{text}");
    if let Some(p) = flag(&flags, "json") {
        crate::write(Path::new(p), &serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?)?;
    }
    Ok(clean)
}
