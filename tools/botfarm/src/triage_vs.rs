//! `botfarm triage <run> --vs <prev-run>`: every cause's change between two runs, split into
//! "vanilla/capture changed" and "our code changed". Each compared scenario (same template and
//! seed in both runs) is replayed once more with the previous run's archived binary
//! (`archive.rs`) into `s<n>/replay-<commit>/`, so per cause: A = prev run, B = new captures on the
//! old binary, C = new run; B − A is the capture's share, C − B ours. B's end save is re-judged
//! by the current `replay statediff --report` (`rejudge`), so A/B/C share one differ + allow-list. Writes
//! `<run>/triage-vs-<prev>.md` and `.json`. Run it under the gate lock (it replays, `--jobs` at once).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};

use crate::archive::{self, RunInfo};
use crate::config::Config;
use crate::proc::{self, Outcome};
use crate::replay;
use crate::scenario::Record;
use crate::triage::{self, Opts};

/// Rows written to the markdown (the json has all).
const ROWS: usize = 80;

/// Cause → count over the compared scenarios, and the differing actions.
#[derive(Default)]
struct Side {
    counts: BTreeMap<String, u64>,
    differ: u64,
}

impl Side {
    fn add(&mut self, cfg: &Config, run: &Path, sdir: &Path, n: u32, r: &Value) {
        self.differ += r["totals"]["differ"].as_u64().unwrap_or(0);
        for row in triage::causes(cfg, run, sdir, n, r) {
            *self.counts.entry(row.cause).or_default() += row.count;
        }
    }
}

fn old_binary(cfg: &Config, prev: &Path, o: &Opts) -> Result<PathBuf, String> {
    let bins = archive::bins(cfg);
    if let Some(b) = &o.vs_bin {
        return archive::find(&bins, b);
    }
    let ri = RunInfo::load(prev).ok_or_else(|| format!("{} has no run.json: pass --vs-bin <commit|path>", prev.display()))?;
    archive::find(&bins, &ri.replay.commit).or_else(|e| ri.archived.filter(|p| p.exists()).ok_or(e))
}

/// The archive dir's commit (or `alt` for a binary elsewhere), cut to 10.
fn tag(exe: &Path, bins: &Path) -> String {
    let dir = exe.parent().filter(|d| d.parent() == Some(bins));
    let name = dir.and_then(|d| d.file_name()).map_or_else(|| "alt".into(), |n| n.to_string_lossy().into_owned());
    name.chars().take(10).collect()
}

fn same_scenario(a: &Record, b: &Record) -> bool {
    a.scenario == b.scenario && a.seed == b.seed
}

/// `prev == dir` (`rebank`): prev bin = the run's own replays, nothing re-replayed; every change is ours.
pub fn write(cfg: &Config, dir: &Path, prev: &Path, o: &Opts) -> Result<PathBuf, String> {
    let own = dir == prev;
    let (old, sub) = if own {
        let ri = RunInfo::load(dir);
        (ri.map_or_else(|| PathBuf::from("(the run's own replays)"), |ri| ri.archived.unwrap_or(ri.exe)), "replay".to_owned())
    } else {
        let old = old_binary(cfg, prev, o)?;
        let sub = format!("replay-{}", tag(&old, &archive::bins(cfg)));
        (old, sub)
    };
    let prev_recs: BTreeMap<u32, Record> = crate::report::records(prev).into_iter().map(|r| (r.n, r)).collect();
    let report = |sdir: &Path, d: &str| replay::load(&sdir.join(d).join("report.json")).ok();
    let mut skipped = Vec::new();
    let pairs: Vec<(Record, Value, Value)> = crate::report::records(dir)
        .into_iter()
        .filter(|r| o.wants(r.n))
        .filter_map(|r| {
            let (sdir, pdir) = (dir.join(format!("s{}", r.n)), prev.join(format!("s{}", r.n)));
            let ok = prev_recs.get(&r.n).is_some_and(|p| same_scenario(p, &r)) && sdir.join("tap.jsonl").exists();
            match (ok, report(&sdir, &o.replay_dir), report(&pdir, "replay")) {
                (true, Some(c), Some(a)) => Some((r, a, c)),
                _ => {
                    skipped.push(r.n);
                    None
                }
            }
        })
        .collect();
    let ri = RunInfo::load(dir);
    let todo: Vec<&(Record, Value, Value)> = pairs.iter().filter(|(r, ..)| report(&dir.join(format!("s{}", r.n)), &sub).is_none()).collect();
    eprintln!("botfarm triage --vs: {} scenarios compared, {} to replay with {}", pairs.len(), todo.len(), old.display());
    let failed = Mutex::new(Vec::new());
    let next = Mutex::new(todo.into_iter());
    std::thread::scope(|s| {
        for _ in 0..o.jobs.max(1) {
            s.spawn(|| {
                while let Some((r, _, c)) = { next.lock().unwrap_or_else(|e| e.into_inner()).next() } {
                    if let Err(e) = rerun(cfg, ri.as_ref(), dir, r.n, c, &old, &sub) {
                        failed.lock().unwrap_or_else(|e| e.into_inner()).push(format!("s{}: {e}", r.n));
                    }
                }
            });
        }
    });
    let mut failed = failed.into_inner().unwrap_or_default();
    if !own {
        for (r, ..) in &pairs {
            if let Err(e) = rejudge(cfg, &dir.join(format!("s{}", r.n)), &sub) {
                failed.push(format!("s{}: {e}", r.n));
            }
        }
    }
    let (mut a, mut b, mut c) = (Side::default(), Side::default(), Side::default());
    let mut compared = Vec::new();
    for (r, ra, rc) in &pairs {
        let sdir = dir.join(format!("s{}", r.n));
        let Some(rb) = report(&sdir, &sub) else { continue };
        a.add(cfg, prev, &prev.join(format!("s{}", r.n)), r.n, ra);
        b.add(cfg, dir, &sdir, r.n, &rb);
        c.add(cfg, dir, &sdir, r.n, rc);
        compared.push(r.n);
    }
    let rows = table(&a, &b, &c);
    let stem = if own {
        format!("triage-{}-vs-own", o.replay_dir)
    } else {
        format!("triage-vs-{}", prev.file_name().map_or("prev".into(), |n| n.to_string_lossy().into_owned()))
    };
    let js = json!({ "old_binary": old, "compared": compared, "skipped": skipped, "failed": failed,
        "differ": [a.differ, b.differ, c.differ], "causes": rows.iter().map(|r| json!({"cause": r.0, "prev": r.1, "prev_bin": r.2, "new": r.3, "verdict": verdict(r)})).collect::<Vec<_>>() });
    let path = dir.join(format!("{stem}.md"));
    std::fs::write(dir.join(format!("{stem}.json")), serde_json::to_string_pretty(&js).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let md = markdown(dir, prev, &old, &compared, &skipped, &failed, (&a, &b, &c), &rows);
    std::fs::write(&path, md).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// `botfarm --vs-bin`: replays the just-landed `s<n>` with that binary into the sub-dir [`write`]
/// looks for, so the hunt's `triage --vs` has nothing left to replay.
pub fn prereplay(cfg: &Config, run: &Path, n: u32, report: &Value) -> Result<(), String> {
    let Some(b) = &cfg.vs_bin else { return Ok(()) };
    let bins = archive::bins(cfg);
    let old = archive::find(&bins, b)?;
    rerun(cfg, RunInfo::load(run).as_ref(), run, n, report, &old, &format!("replay-{}", tag(&old, &bins)))
}

/// Replays `s<n>` with `old` into `s<n>/<sub>`, with the flags the run used but `old`'s colliders.
pub fn rerun(cfg: &Config, ri: Option<&RunInfo>, dir: &Path, n: u32, c: &Value, old: &Path, sub: &str) -> Result<(), String> {
    let sdir = dir.join(format!("s{n}"));
    let map = triage::window_map(dir, &sdir);
    let ids = ri.map_or_else(|| triage::report_ids(c), |ri| ri.ids.clone());
    let colliders = archive::colliders_for(cfg, old).unwrap_or_else(|| ri.map_or(&cfg.colliders, |ri| &ri.colliders).clone());
    let job = replay::Job {
        exe: old,
        dir: &sdir,
        n,
        map: map.as_deref(),
        colliders: &colliders,
        ids: &ids,
        timeout: Duration::from_secs(u64::from(cfg.replay_timeout)),
        console: c["console"].is_object(),
        probes: ri.map_or(cfg.probes.as_deref(), |ri| ri.probes.as_deref()),
        seg: None,
    };
    let out = sdir.join(sub);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut cmd = replay::command(&job, &out);
    let o = proc::run_logged(&mut cmd, &sdir.join(format!("{sub}.log")), job.timeout);
    replay::drop_bulky(&out);
    match o {
        Outcome::Exited(0 | 1) => Ok(()),
        o => Err(format!("replay {o} (see {sub}.log)")),
    }
}

/// Re-judges `s<n>/<sub>`'s end save with the current replay binary, once: the old binary's own
/// differ reads today's allow-list with its old parser, so its state rows aren't comparable.
fn rejudge(cfg: &Config, sdir: &Path, sub: &str) -> Result<(), String> {
    let out = sdir.join(sub);
    let Ok(r) = replay::load(&out.join("report.json")) else { return Ok(()) };
    let (ours, van) = (out.join("ours.end.sav"), sdir.join("window.end.sav"));
    if r.get("state_rejudged").is_some() || r.get("state").is_none() || !ours.exists() || !van.exists() {
        return Ok(());
    }
    let mut cmd = std::process::Command::new(cfg.exe("replay"));
    cmd.arg("statediff").arg(&van).arg(&ours).arg("--start").arg(sdir.join("window.sav")).arg("--report").arg(out.join("report.json"));
    if out.join("idmap.json").exists() {
        cmd.arg("--idmap").arg(out.join("idmap.json"));
    }
    match proc::run_logged(&mut cmd, &sdir.join(format!("{sub}.statediff.log")), Duration::from_secs(300)) {
        Outcome::Exited(0 | 1) => Ok(()),
        o => Err(format!("statediff {o} (see {sub}.statediff.log)")),
    }
}

/// (cause, A, B, C), the largest |C − A| first.
type Row = (String, u64, u64, u64);

fn table(a: &Side, b: &Side, c: &Side) -> Vec<Row> {
    let keys: std::collections::BTreeSet<&String> = a.counts.keys().chain(b.counts.keys()).chain(c.counts.keys()).collect();
    let get = |s: &Side, k: &str| s.counts.get(k).copied().unwrap_or(0);
    let mut rows: Vec<Row> = keys.into_iter().map(|k| (k.clone(), get(a, k), get(b, k), get(c, k))).filter(|r| r.1 != r.3 || r.2 != r.3).collect();
    rows.sort_by(|x, y| x.3.abs_diff(x.1).cmp(&y.3.abs_diff(y.1)).reverse().then_with(|| x.0.cmp(&y.0)));
    rows
}

fn verdict(&(_, a, b, c): &Row) -> &'static str {
    match (b == c, a == b) {
        (true, true) => "same",
        (true, false) => "vanilla",
        (false, true) => "ours",
        (false, false) => "mixed",
    }
}

#[allow(clippy::too_many_arguments)]
fn markdown(dir: &Path, prev: &Path, old: &Path, compared: &[u32], skipped: &[u32], failed: &[String], (a, b, c): (&Side, &Side, &Side), rows: &[Row]) -> String {
    let name = |p: &Path| p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let list = |v: &[u32]| v.iter().map(|n| format!("s{n}")).collect::<Vec<_>>().join(" ");
    let mut s = format!(
        "# Triage: {} vs {}\n\nPer cause over the compared scenarios: **prev** = {} replays, **prev bin** = {}'s captures on {}'s \
         binary (`{}`), **new** = {}'s own replays. vanilla Δ = prev bin − prev (capture changed), ours Δ = new − prev bin \
         (our code changed); verdict `vanilla`/`ours`/`mixed`.\n\n- compared: {}\n- skipped (template/seed differ, pruned or no report): {}\n",
        name(dir), name(prev), name(prev), name(dir), name(prev), old.display(), name(dir), list(compared), list(skipped)
    );
    for f in failed {
        _ = writeln!(s, "- replay failed: {f}");
    }
    _ = writeln!(s, "- differing actions: prev {}, prev bin {}, new {}\n", a.differ, b.differ, c.differ);
    s.push_str("| # | cause | prev | prev bin | new | vanilla Δ | ours Δ | verdict |\n|---|---|---|---|---|---|---|---|\n");
    let d = |x: u64, y: u64| format!("{:+}", y as i64 - x as i64);
    for (i, r) in rows.iter().take(ROWS).enumerate() {
        _ = writeln!(s, "| {} | {} | {} | {} | {} | {} | {} | {} |", i + 1, r.0.replace('|', "\\|"), r.1, r.2, r.3, d(r.1, r.2), d(r.2, r.3), verdict(r));
    }
    if rows.len() > ROWS {
        _ = writeln!(s, "\n{} more changed causes in the .json.", rows.len() - ROWS);
    }
    s
}
