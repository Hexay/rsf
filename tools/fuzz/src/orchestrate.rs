//! `fuzz run`: `--jobs` worker processes over interleaved seeds, then one report. A worker that
//! dies without a result aborted: its seed is re-run alone with every op logged before it runs,
//! and the log up to the abort is the case.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Instant;

use crate::campaign::Stats;
use crate::case::{Case, Op};
use crate::generate::ADMINS;
use crate::report::{Finding, markdown, merge, save};
use crate::worker;

pub struct RunOpts {
    pub seconds: f64,
    pub jobs: u64,
    pub seed: u64,
    pub world: String,
    pub slow_ms: u128,
    pub out: PathBuf,
}

pub fn run(o: &RunOpts) -> Result<BTreeMap<String, Finding>, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let tmp = o.out.join("run");
    std::fs::create_dir_all(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let started = Instant::now();
    let mut kids: Vec<(u64, Child)> = Vec::new();
    for i in 0..o.jobs {
        let _ = std::fs::remove_file(tmp.join(format!("worker-{i}.json")));
        let child = worker_cmd(&exe, o, &tmp, i)
            .arg("--seconds")
            .arg(o.seconds.to_string())
            .spawn()
            .map_err(|e| format!("spawn worker: {e}"))?;
        kids.push((i, child));
    }
    let mut stats = Stats::default();
    let mut found = BTreeMap::new();
    for (i, mut child) in kids {
        let status = child.wait().map_err(|e| e.to_string())?;
        let result = tmp.join(format!("worker-{i}.json"));
        match std::fs::read_to_string(&result).ok().and_then(|s| serde_json::from_str::<worker::Result>(&s).ok()) {
            Some(r) => {
                stats.sims += r.stats.sims;
                stats.episodes += r.stats.episodes;
                stats.ops += r.stats.ops;
                stats.slow_noise += r.stats.slow_noise;
                stats.joins += r.stats.joins;
                stats.awake += r.stats.awake;
                for (k, n) in r.stats.junk_kicks {
                    *stats.junk_kicks.entry(k).or_default() += n;
                }
                for f in r.findings.into_values() {
                    merge(&mut found, f);
                }
            }
            None => {
                let seed: u64 = std::fs::read_to_string(tmp.join(format!("worker-{i}.seed")))
                    .ok()
                    .and_then(|s| s.trim().parse().ok())
                    .unwrap_or(o.seed + i);
                eprintln!("fuzz: worker {i} died ({status}) on seed {seed}; re-running it with an op log");
                merge(&mut found, abort(&exe, o, &tmp, seed, &status.to_string())?);
            }
        }
    }
    let md = markdown(&found, &stats, started.elapsed().as_secs_f64(), &format!("sim, {} world", o.world));
    std::fs::write(o.out.join("report.md"), &md).map_err(|e| e.to_string())?;
    print!("{md}");
    Ok(found)
}

fn worker_cmd(exe: &Path, o: &RunOpts, tmp: &Path, i: u64) -> Command {
    let mut c = Command::new(exe);
    c.arg("worker")
        .args(["--seed", &(o.seed + i).to_string(), "--stride", &o.jobs.to_string()])
        .args(["--world", &o.world, "--slow-ms", &o.slow_ms.to_string()])
        .arg("--out")
        .arg(&o.out)
        .arg("--result")
        .arg(tmp.join(format!("worker-{i}.json")))
        .arg("--progress")
        .arg(tmp.join(format!("worker-{i}.seed")));
    c
}

fn abort(exe: &Path, o: &RunOpts, tmp: &Path, seed: u64, status: &str) -> Result<Finding, String> {
    let log = tmp.join(format!("abort-{seed}.ops.jsonl"));
    let _ = std::fs::remove_file(&log);
    let st = Command::new(exe)
        .args(["batch", "--seed", &seed.to_string(), "--world", &o.world, "--slow-ms", &o.slow_ms.to_string()])
        .arg("--log")
        .arg(&log)
        .status()
        .map_err(|e| e.to_string())?;
    let ops: Vec<Op> = std::fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let case = Case { seed, world: o.world.clone(), moderators: ADMINS.to_vec(), ops };
    let f = Finding {
        sig: crate::failure::slug(&format!("abort-{status}")),
        detail: format!("process died: {status} (re-run: {st}); the last op is the one that killed it"),
        count: 1,
        seeds: vec![seed],
        ops_full: case.ops.len(),
        ops_min: case.ops.len(),
        reproduced: !st.success(),
    };
    save(&o.out, &f, &case, &case)?;
    Ok(f)
}
