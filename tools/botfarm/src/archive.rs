//! Replay binaries kept per commit, `out/bin/<commit>/` (`replay`, the libsteam_api.so beside it,
//! `build.json`), the newest [`KEEP`] by archive time. A run records the binary it replays with in
//! `<run>/run.json`, so `botfarm triage --vs` can replay a later run's windows with it
//! (docs/net/BOTFARM-RUN.md § Comparing runs).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::throughput::unix_now;

pub const KEEP: usize = 15;
const LIB: &str = "libsteam_api.so";

/// `replay --build-info`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Build {
    pub commit: String,
    pub dirty: bool,
    pub profile: String,
}

/// `<run>/run.json`: what the run's replays ran with, enough to re-run one with another binary.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RunInfo {
    pub replay: Build,
    pub exe: PathBuf,
    /// The archived copy (`None`: a dirty or unstamped build, not archived).
    pub archived: Option<PathBuf>,
    pub probes: Option<PathBuf>,
    pub colliders: PathBuf,
    pub console: bool,
    pub ids: Vec<u64>,
    #[serde(default)]
    pub segment: Option<u32>,
}

impl RunInfo {
    pub fn load(run_dir: &Path) -> Option<Self> {
        serde_json::from_str(&std::fs::read_to_string(run_dir.join("run.json")).ok()?).ok()
    }
}

pub fn bins(cfg: &Config) -> PathBuf {
    cfg.root.parent().unwrap_or(Path::new("out")).join("bin")
}

pub fn info(exe: &Path) -> Result<Build, String> {
    let out = std::process::Command::new(exe).arg("--build-info").output().map_err(|e| format!("{}: {e}", exe.display()))?;
    serde_json::from_slice(&out.stdout).map_err(|e| format!("{} --build-info (built before the stamp?): {e}", exe.display()))
}

/// Copies `exe` (+ its libsteam) to `bins/<commit>/` unless there, then prunes to [`KEEP`].
pub fn archive(bins: &Path, exe: &Path, b: &Build) -> Result<PathBuf, String> {
    if b.dirty || b.commit.is_empty() {
        return Err(format!("{} is a dirty or unstamped build ({b:?}): not archived", exe.display()));
    }
    let dir = bins.join(&b.commit);
    let dest = dir.join("replay");
    if !dest.exists() {
        let io = |e: std::io::Error| format!("{}: {e}", dir.display());
        std::fs::create_dir_all(&dir).map_err(io)?;
        let lib = exe.with_file_name(LIB);
        if lib.exists() {
            std::fs::copy(&lib, dir.join(LIB)).map_err(io)?;
        }
        let tmp = dir.join("replay.tmp");
        std::fs::copy(exe, &tmp).map_err(io)?;
        std::fs::rename(&tmp, &dest).map_err(io)?;
        let meta = serde_json::json!({ "commit": b.commit, "profile": b.profile, "archived": unix_now(), "from": exe });
        std::fs::write(dir.join("build.json"), meta.to_string()).map_err(io)?;
    }
    prune(bins);
    Ok(dest)
}

fn prune(bins: &Path) {
    let Ok(rd) = std::fs::read_dir(bins) else { return };
    let mut dirs: Vec<(f64, PathBuf)> = rd
        .filter_map(Result::ok)
        .filter_map(|e| {
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(e.path().join("build.json")).ok()?).ok()?;
            Some((v["archived"].as_f64()?, e.path()))
        })
        .collect();
    dirs.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, d) in dirs.into_iter().skip(KEEP) {
        _ = std::fs::remove_dir_all(d);
    }
}

/// An archived binary by commit (a unique prefix), or a path to one.
pub fn find(bins: &Path, what: &str) -> Result<PathBuf, String> {
    let p = Path::new(what);
    if p.is_file() {
        return Ok(p.to_path_buf());
    }
    let hits: Vec<PathBuf> = std::fs::read_dir(bins)
        .map_err(|e| format!("{}: {e}", bins.display()))?
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with(what))
        .map(|e| e.path().join("replay"))
        .filter(|p| p.exists())
        .collect();
    match hits.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(format!("no archived replay for {what} in {}", bins.display())),
        _ => Err(format!("{what} is ambiguous in {}", bins.display())),
    }
}

/// The colliders file a run replayed archived binary `exe` with (newest such `run.json`): an older
/// binary can't read a newer bake format (colliders4.bin's magic), so a re-replay must use it.
pub fn colliders_for(cfg: &Config, exe: &Path) -> Option<PathBuf> {
    let commit = exe.parent()?.file_name()?.to_string_lossy().into_owned();
    let mut runs: Vec<(std::time::SystemTime, RunInfo)> = std::fs::read_dir(&cfg.root)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let p = e.path().join("run.json");
            Some((p.metadata().ok()?.modified().ok()?, RunInfo::load(&e.path())?))
        })
        .filter(|(_, ri)| ri.replay.commit == commit || ri.archived.as_deref() == Some(exe))
        .collect();
    runs.sort_by_key(|r| std::cmp::Reverse(r.0));
    runs.into_iter().next().map(|(_, ri)| ri.colliders)
}

/// Archives the run's replay binary (when clean) and writes `run.json`.
pub fn record_run(cfg: &Config) -> Result<RunInfo, String> {
    let exe = cfg.exe("replay");
    let replay = info(&exe)?;
    let archived = archive(&bins(cfg), &exe, &replay).map_err(|e| eprintln!("botfarm: {e}")).ok();
    let ri = RunInfo {
        replay,
        exe,
        archived,
        probes: cfg.probes.clone(),
        colliders: cfg.colliders.clone(),
        console: cfg.console,
        ids: cfg.ids(),
        segment: cfg.segment,
    };
    let path = cfg.run_dir().join("run.json");
    std::fs::write(&path, serde_json::to_string_pretty(&ri).map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(ri)
}

/// `botfarm archive [--exe PATH] [--commit SHA --profile P]`: the second form archives a binary
/// built before the stamp.
pub fn main(cfg: &Config, args: &[String]) -> Result<PathBuf, String> {
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let exe = get("--exe").map_or_else(|| cfg.exe("replay"), PathBuf::from);
    let b = match get("--commit") {
        Some(commit) => Build { commit, dirty: false, profile: get("--profile").unwrap_or_else(|| "sim".into()) },
        None => info(&exe)?,
    };
    archive(&bins(cfg), &exe, &b)
}
