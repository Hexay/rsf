//! `botfarm rebank [RUN…] [--last K] [--jobs N]`: the banked windows of earlier hunts re-measured
//! with this build's replay, no vanilla (docs/net/BOTFARM-RUN.md § Rebank). Each window replays
//! into `s<n>/rebank-<commit10>/` (a cache per commit; a dirty build always re-replays into
//! `rebank-dirty/`), then per run `triage-<sub>.md` and the comparison with the run's own replays
//! (its binary at hunt time, `triage_vs`) `triage-<sub>-vs-own.{md,json}`, and one summary over
//! all runs `<root>/rebank-<sub>.md`. Run it under the gate lock.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use serde_json::Value;

use crate::archive::{self, RunInfo};
use crate::config::{self, Config};
use crate::triage::{self, Opts};

const DEFAULT_LAST: usize = 3;
const ROWS: usize = 60;

pub fn main(args: Vec<String>) -> Result<PathBuf, String> {
    let (mut runs, mut last, mut jobs, mut rest) = (Vec::new(), DEFAULT_LAST, 2, Vec::new());
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let mut num = || it.next().and_then(|v| v.parse().ok()).ok_or_else(|| format!("{a} needs a number"));
        match a.as_str() {
            "--last" => last = num()?,
            "--jobs" | "-j" => jobs = num()?,
            "--stub" | "--console" => rest.push(a),
            s if s.starts_with('-') => {
                rest.push(a.clone());
                rest.extend(it.next());
            }
            _ => runs.push(a),
        }
    }
    let cfg = config::parse(rest.into_iter())?;
    let dirs: Vec<PathBuf> = if runs.is_empty() { newest_hunts(&cfg.root, last) } else { runs.iter().map(|r| triage::run_dir(&cfg, r)).collect() };
    if dirs.is_empty() {
        return Err(format!("no hunt-<n> runs under {}", cfg.root.display()));
    }
    let exe = cfg.exe("replay");
    let b = archive::info(&exe)?;
    let sub = if b.dirty { "rebank-dirty".to_owned() } else { format!("rebank-{}", &b.commit[..b.commit.len().min(10)]) };
    let t = Instant::now();
    let (todo, cached) = windows(&dirs, &sub, b.dirty);
    eprintln!("botfarm rebank: {} runs, {} windows to replay, {cached} cached, {} at once, with {}", dirs.len(), todo.len(), jobs, exe.display());
    let failed = replay_all(&cfg, &todo, &exe, &sub, jobs);
    let replay_s = t.elapsed().as_secs_f64();
    let opts = Opts { replay_dir: sub.clone(), vs: None, vs_bin: None, only: None, jobs, segments: false };
    let mut per_run = Vec::new();
    for d in &dirs {
        let name = d.to_string_lossy().into_owned();
        triage::write(&cfg, &name, &opts)?;
        crate::triage_vs::write(&cfg, d, d, &opts)?;
        let js = std::fs::read_to_string(d.join(format!("triage-{sub}-vs-own.json"))).map_err(|e| e.to_string())?;
        per_run.push((d.clone(), serde_json::from_str::<Value>(&js).map_err(|e| e.to_string())?));
    }
    let path = cfg.root.join(format!("{sub}.md"));
    let md = summary(&exe, &b.commit, &per_run, (todo.len(), cached, &failed), (replay_s, t.elapsed().as_secs_f64()));
    std::fs::write(&path, md).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// The newest `k` `hunt-<n>` runs by number (an aborted `hunt-5-oom` is not one).
fn newest_hunts(root: &Path, k: usize) -> Vec<PathBuf> {
    let mut hunts: Vec<(u32, PathBuf)> = std::fs::read_dir(root)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .filter_map(|e| Some((e.file_name().to_str()?.strip_prefix("hunt-")?.parse().ok()?, e.path())))
                .filter(|(_, p): &(u32, PathBuf)| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    hunts.sort();
    hunts.into_iter().rev().take(k).rev().map(|h| h.1).collect()
}

/// (run, n, the run's own report) still to replay into `sub`, and how many are cached.
fn windows(dirs: &[PathBuf], sub: &str, redo: bool) -> (Vec<(PathBuf, u32, Value)>, usize) {
    let (mut todo, mut cached) = (Vec::new(), 0);
    for d in dirs {
        for r in crate::report::records(d) {
            let sdir = d.join(format!("s{}", r.n));
            let Ok(own) = crate::replay::load(&sdir.join("replay/report.json")) else { continue };
            if !sdir.join("tap.jsonl").exists() {
                continue;
            }
            if !redo && sdir.join(sub).join("report.json").exists() {
                cached += 1;
            } else {
                _ = std::fs::remove_dir_all(sdir.join(sub));
                todo.push((d.clone(), r.n, own));
            }
        }
    }
    (todo, cached)
}

fn replay_all(cfg: &Config, todo: &[(PathBuf, u32, Value)], exe: &Path, sub: &str, jobs: usize) -> Vec<String> {
    let infos: BTreeMap<&PathBuf, Option<RunInfo>> = todo.iter().map(|(d, ..)| (d, RunInfo::load(d))).collect();
    let next = Mutex::new(todo.iter());
    let failed = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs.max(1) {
            s.spawn(|| {
                while let Some((d, n, own)) = { next.lock().unwrap_or_else(|e| e.into_inner()).next() } {
                    if let Err(e) = crate::triage_vs::rerun(cfg, infos[d].as_ref(), d, *n, own, exe, sub) {
                        failed.lock().unwrap_or_else(|e| e.into_inner()).push(format!("{}/s{n}: {e}", d.display()));
                    }
                }
            });
        }
    });
    failed.into_inner().unwrap_or_default()
}

fn summary(exe: &Path, commit: &str, runs: &[(PathBuf, Value)], (replayed, cached, failed): (usize, usize, &[String]), (replay_s, wall_s): (f64, f64)) -> String {
    let mut s = format!(
        "# Rebank with {commit}\n\nBinary `{}`. {replayed} windows replayed in {replay_s:.0} s ({cached} cached), {wall_s:.0} s with triage. \
         **own** = each run's replays at hunt time, **new** = this binary on the same captures.\n\n",
        exe.display()
    );
    for f in failed {
        _ = writeln!(s, "- replay failed: {f}");
    }
    s.push_str("| run | compared | differing actions own → new |\n|---|---|---|\n");
    let mut causes: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for (d, js) in runs {
        let n = |i: usize| js["differ"][i].as_u64().unwrap_or(0);
        let name = d.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        _ = writeln!(s, "| {name} | {} | {} → {} |", js["compared"].as_array().map_or(0, Vec::len), n(0), n(2));
        for c in js["causes"].as_array().into_iter().flatten() {
            let e = causes.entry(c["cause"].as_str().unwrap_or("?").to_owned()).or_default();
            e.0 += c["prev"].as_u64().unwrap_or(0);
            e.1 += c["new"].as_u64().unwrap_or(0);
        }
    }
    let mut rows: Vec<_> = causes.into_iter().filter(|(_, (a, b))| a != b).collect();
    rows.sort_by(|x, y| x.1.1.abs_diff(x.1.0).cmp(&y.1.1.abs_diff(y.1.0)).reverse().then_with(|| x.0.cmp(&y.0)));
    _ = writeln!(s, "\n{} causes changed over all runs (per run: `<run>/triage-<sub>-vs-own.md`).\n", rows.len());
    s.push_str("| # | cause | own | new | Δ |\n|---|---|---|---|---|\n");
    for (i, (c, (a, b))) in rows.iter().take(ROWS).enumerate() {
        _ = writeln!(s, "| {} | {} | {a} | {b} | {:+} |", i + 1, c.replace('|', "\\|"), *b as i64 - *a as i64);
    }
    s
}
