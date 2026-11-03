//! One scenario: save + start marker, the bots, end marker, the window cut out of the live
//! capture, its replay against ours, coverage merged; `s<n>/scenario.json` records it all.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::bots;
use crate::capture::{self, CovLine, Offsets};
use crate::config::Config;
use crate::coverage::{Coverage, Stat, Stats};
use crate::proc::Outcome;
use crate::replay;
use crate::surface::{CONSOLE, MESSAGE, Surface};
use crate::throughput::{self, Phases, timed};
use crate::handle::Handle;
use crate::vanilla::Vanilla;
use crate::vlog;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Record {
    pub n: u32,
    pub scenario: String,
    pub seed: u64,
    pub vanilla: u32,
    /// `ok`, `setup-failed`, `bots-crashed`, `bots-hung`, `replay-failed`, `vanilla-died`.
    pub status: String,
    pub error: Option<String>,
    pub window: Option<(f64, f64)>,
    pub bots: String,
    pub gaps_before: usize,
    pub coverage_lines: usize,
    pub kicks: usize,
    /// `(section, key, stat)` per entry the window touched.
    pub stats: Vec<(String, String, Stat)>,
    /// `section:key` accepted for the first time in any run.
    pub new_keys: Vec<String>,
    pub replay: Option<replay::Summary>,
    /// Capture, save and replay outputs kept (divergent or new coverage).
    pub kept: bool,
    #[serde(default)]
    pub phases: Phases,
    /// Bots in the scenario (groups × bots per group) and the game actions they logged.
    #[serde(default)]
    pub bots_total: u32,
    #[serde(default)]
    pub bot_actions: usize,
    /// Exceptions in vanilla's server.log during the window (`vlog::exceptions`).
    #[serde(default)]
    pub vanilla_exceptions: Vec<String>,
}

impl Record {
    pub fn diverged(&self) -> bool {
        self.replay.as_ref().is_some_and(|r| {
            r.connections
                .iter()
                .any(|c| c.differ > 0 || c.kicked.is_some() || c.first_divergence.is_some())
        })
    }

    pub fn load(path: &Path) -> Option<Self> {
        serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
    }
}

pub struct Ctx<'a> {
    pub cfg: &'a Config,
    pub surface: &'a Surface,
    pub coverage: &'a mut Coverage,
    pub coverage_path: &'a Path,
    pub map: Option<&'a Path>,
    pub rallies: Option<&'a Path>,
    /// Seconds the vanilla boot before this scenario took (0 when it reused the server).
    pub boot_s: f64,
}

/// Window, bots outcome and the scenario's coverage lines.
pub type Recorded = ((f64, f64), Outcome, Vec<CovLine>);

/// Save to `<dir>/window.sav`, `start-<n>`, `play`, `end-<n>`, the live files sliced into `dir`.
/// `Err` = the setup broke.
pub fn record_window(v: &Handle, n: u32, dir: &Path, ph: &mut Phases, play: impl FnOnce() -> Outcome) -> Result<Recorded, String> {
    let tap = v.live("tap.jsonl");
    let offsets = Offsets::take(&[tap.clone(), v.live("rand.jsonl"), v.live("coverage.jsonl"), v.live("probe.jsonl")])
        .also(v.dir.join("server.log"), vlog::FILE);
    let from = capture::len(&tap);
    timed(&mut ph.save, || v.save_to(&dir.join("window.sav")))?;
    let t0 = timed(&mut ph.capture, || {
        v.console(&format!("rsf.mark start-{n}"))?;
        capture::wait_mark(&tap, from, &format!("start-{n}"))
    })?;
    let bots = timed(&mut ph.play, play);
    let t1 = timed(&mut ph.capture, || -> Result<f64, String> {
        v.console(&format!("rsf.mark end-{n}"))?;
        let t1 = capture::wait_mark(&tap, from, &format!("end-{n}"))?;
        // The mod flushes tap/coverage every second.
        std::thread::sleep(Duration::from_millis(1500));
        offsets.slice_into(dir)?;
        Ok(t1)
    })?;
    Ok(((t0, t1), bots, capture::coverage_lines(&dir.join("coverage.jsonl"), (t0, t1))))
}

pub fn run(cx: &mut Ctx, v: &mut Vanilla, vanilla_k: u32, n: u32, scenario: &str) -> Record {
    let dir = cx.cfg.run_dir().join(format!("s{n}"));
    _ = std::fs::create_dir_all(&dir);
    let seed = cx.cfg.seed + u64::from(n);
    let gaps = cx.coverage.gaps(cx.surface);
    let mut rec = Record {
        n,
        scenario: scenario.into(),
        seed,
        vanilla: vanilla_k,
        gaps_before: gaps.len(),
        bots_total: cx.cfg.bots * cx.cfg.groups,
        ..Record::default()
    };
    rec.phases.boot = std::mem::take(&mut cx.boot_s);
    let gap_list: Vec<_> = gaps
        .iter()
        .take(500)
        .map(|(k, g)| (k.0, k.1.as_str(), g.as_str()))
        .collect();
    _ = std::fs::write(
        dir.join("gaps.json"),
        serde_json::to_string_pretty(&gap_list).unwrap_or_default(),
    );
    let stub_gaps = gaps
        .iter()
        .filter(|(k, g)| k.0 == CONSOLE && g.as_str() == "console")
        .map(|(k, _)| {
            (
                k.1.clone(),
                cx.surface
                    .console_args
                    .get(&k.1)
                    .cloned()
                    .unwrap_or_default(),
            )
        })
        .collect();
    let plan = bots::Plan {
        scenario,
        seed,
        dir: &dir,
        coverage: cx.coverage_path,
        map: cx.map,
        rallies: cx.rallies,
        gaps: stub_gaps,
        script: None,
        rally: None,
    };
    let recorded = record_window(v, n, &dir, &mut rec.phases, || bots::run(cx.cfg, &plan));
    rec.bot_actions = throughput::count_actions(&dir.join("bots").join("bot.jsonl"));
    rec.vanilla_exceptions = vlog::exceptions_in(&dir);
    let (window, bots, lines) = match recorded {
        Ok(x) => x,
        Err(e) => {
            rec.status = if v.alive() {
                "setup-failed"
            } else {
                "vanilla-died"
            }
            .into();
            rec.error = Some(e);
            return finish(cx, rec, &dir, &Stats::new());
        }
    };
    rec.window = Some(window);
    rec.bots = bots.to_string();
    rec.coverage_lines = lines.len();
    rec.kicks = lines.iter().filter(|l| l.kind == "kick").count();
    rec.status = match bots {
        Outcome::Exited(0) => "ok",
        Outcome::Hung => "bots-hung",
        _ => "bots-crashed",
    }
    .into();
    let mut verdicts = vec![None; lines.len()];
    if rec.status == "ok" {
        let job = replay::Job {
            exe: &cx.cfg.exe("replay"),
            dir: &dir,
            n,
            map: cx.map,
            colliders: &cx.cfg.colliders,
            ids: &cx.cfg.ids(),
            timeout: Duration::from_secs(u64::from(cx.cfg.replay_timeout)),
            console: cx.cfg.console,
        };
        let replayed = timed(&mut rec.phases.replay, || {
            replay::run(&job).and_then(|_| replay::load(&dir.join("replay").join("report.json")))
        });
        match replayed {
            Ok(report) => {
                verdicts = replay::verify(&report, &lines);
                rec.replay = Some(replay::summarize(&report));
            }
            Err(e) => {
                rec.status = "replay-failed".into();
                rec.error = Some(e);
            }
        }
    }
    let stats = stats(
        cx.surface,
        &lines,
        &verdicts,
        &capture::inbound(&dir.join("tap.jsonl"), window),
    );
    finish(cx, rec, &dir, &stats)
}

fn stats(
    surface: &Surface,
    lines: &[CovLine],
    verdicts: &[Option<bool>],
    inbound: &[(u64, String)],
) -> Stats {
    let mut out = Stats::new();
    for (l, v) in lines.iter().zip(verdicts) {
        let Some(key) = surface.resolve(l) else {
            continue;
        };
        let s = out.entry(key).or_default();
        s.exercised += 1;
        match &l.reject {
            None if l.ok => s.count += 1,
            r => {
                *s.rejects
                    .entry(r.clone().unwrap_or_else(|| "?".into()))
                    .or_default() += 1
            }
        }
        match v {
            Some(true) => s.verified += 1,
            Some(false) => s.diverged += 1,
            None => {}
        }
    }
    for (_, ty) in inbound {
        let key = (MESSAGE, ty.clone());
        if surface.entries.contains_key(&key) {
            let s = out.entry(key).or_default();
            s.exercised += 1;
            s.count += 1;
        }
    }
    out
}

/// Big files of a scenario that neither diverged nor added coverage.
const PRUNE: [&str; 7] = [
    "tap.jsonl",
    "rand.jsonl",
    "window.sav",
    "replay/ours.jsonl",
    "replay/server.log",
    "replay/pins.json",
    "replay/report.json",
];

fn finish(cx: &mut Ctx, mut rec: Record, dir: &Path, stats: &Stats) -> Record {
    let origin = format!("{}/s{}", cx.cfg.run, rec.n);
    rec.new_keys = cx
        .coverage
        .merge(stats, &origin)
        .into_iter()
        .map(|k| format!("{}:{}", k.0, k.1))
        .collect();
    if let Err(e) = cx.coverage.save(cx.coverage_path) {
        eprintln!("botfarm: {e}");
    }
    rec.stats = stats
        .iter()
        .map(|(k, s)| (k.0.to_owned(), k.1.clone(), s.clone()))
        .collect();
    rec.kept = rec.status != "ok" || rec.diverged() || !rec.new_keys.is_empty() || !rec.vanilla_exceptions.is_empty();
    if !rec.kept {
        for f in PRUNE {
            _ = std::fs::remove_file(dir.join(f));
        }
    }
    if let Ok(s) = serde_json::to_string_pretty(&rec) {
        _ = std::fs::write(dir.join("scenario.json"), s);
    }
    rec
}
