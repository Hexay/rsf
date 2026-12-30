//! One scenario's play half: save + start marker, the bots, end marker, the window cut out of the
//! live capture, its vanilla-side coverage merged at once (the next bots steer by it). The replay
//! half runs in the background (`land.rs`) and writes `s<n>/scenario.json`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::bots;
use crate::capture::{self, CovLine, Offsets};
use crate::config::Config;
use crate::coverage::{Stat, Stats};
use crate::farm::Farm;
use crate::handle::Handle;
use crate::proc::Outcome;
use crate::replay;
use crate::surface::{CONSOLE, MESSAGE, Surface};
use crate::throughput::{self, Phases, timed, unix_now};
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
    /// Unix seconds: the scenario's start (its boot's, when it had one) and its replay's landing.
    #[serde(default)]
    pub started: f64,
    #[serde(default)]
    pub ended: f64,
    /// `--segment`: each segment's replay (`segments.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub segments: Vec<crate::segments::SegResult>,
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
    pub farm: &'a Farm<'a>,
    /// The lane's config: its install and port.
    pub cfg: &'a Config,
    pub map: Option<&'a Path>,
    pub rallies: Option<&'a Path>,
    /// Seconds the vanilla boot before this scenario took (0 when it reused the server).
    pub boot_s: f64,
}

/// A captured scenario whose replay is still to run.
pub struct Played {
    pub rec: Record,
    pub dir: PathBuf,
    pub lines: Vec<CovLine>,
    /// Vanilla-side stats, already merged into the coverage.
    pub stats: Stats,
}

/// Window, bots outcome and the scenario's coverage lines.
pub type Recorded = ((f64, f64), Outcome, Vec<CovLine>);

/// `rsf.clearbodies` (unless `keep_bodies`) + save to `<dir>/window.sav`, `start-<n>`, `play`, `end-<n>`, `save-end-<n>` + save to
/// `<dir>/window.end.sav` (a failure there is logged, not fatal), the live files sliced into
/// `dir`. `Err` = the setup broke.
pub fn record_window(v: &Handle, n: u32, dir: &Path, ph: &mut Phases, keep_bodies: bool, play: impl FnOnce() -> Outcome) -> Result<Recorded, String> {
    let tap = v.live("tap.jsonl");
    let mut offsets = Offsets::take(&[tap.clone(), v.live("rand.jsonl"), v.live("coverage.jsonl"), v.live("probe.jsonl")])
        .also(v.dir.join("server.log"), vlog::FILE);
    if v.live("watch.jsonl").exists() {
        offsets = offsets.also(v.live("watch.jsonl"), "watch.jsonl");
    }
    let from = capture::len(&tap);
    let pre: &[&str] = if keep_bodies { &[] } else { &["rsf.clearbodies"] };
    timed(&mut ph.save, || v.save_after(pre, &dir.join("window.sav")))?;
    v.copy_clans(&dir.join("window.sav"))?;
    v.copy_blueprints(&dir.join("window.sav"))?;
    v.copy_files(&dir.join("window.sav"))?;
    v.copy_emoji(&dir.join("window.sav"))?;
    v.copy_navmesh(&dir.join("window.sav"))?;
    let t0 = timed(&mut ph.capture, || {
        v.console(&format!("rsf.mark start-{n}"))?;
        capture::wait_mark(&tap, from, &format!("start-{n}"))
    })?;
    let bots = timed(&mut ph.play, play);
    let t1 = timed(&mut ph.capture, || {
        v.console(&format!("rsf.mark end-{n}"))?;
        capture::wait_mark(&tap, from, &format!("end-{n}"))
    })?;
    if let Err(e) = timed(&mut ph.save, || end_save(v, n, dir, &tap, from)) {
        eprintln!("botfarm: s{n} end save: {e}");
    }
    timed(&mut ph.capture, || {
        flush_live(v);
        offsets.slice_into(dir)
    })?;
    Ok(((t0, t1), bots, capture::coverage_lines(&dir.join("coverage.jsonl"), (t0, t1))))
}

/// Gets the mod's live streams onto disk: `rsf.flush`, else its own once-a-second flush (an older mod).
fn flush_live(v: &Handle) {
    if !v.console("rsf.flush").is_ok_and(|r| r.contains("rsf.flush done")) {
        std::thread::sleep(Duration::from_millis(1500));
    }
}

/// The end-of-window state: the `save-end-<n>` marker the replay saves ours at, then
/// `server.save` (≥ 1 frame later: the marker's RCON reply comes first) → `window.end.sav`.
fn end_save(v: &Handle, n: u32, dir: &Path, tap: &Path, from: u64) -> Result<(), String> {
    let label = format!("save-end-{n}");
    v.console(&format!("rsf.mark {label}"))?;
    v.save_to(&dir.join("window.end.sav"))?;
    capture::wait_mark(tap, from, &label).map(drop)
}

/// Plays scenario `n` on `v` and merges what vanilla did; the replay is left to [`crate::land`].
pub fn play(cx: &mut Ctx, v: &mut Vanilla, vanilla_k: u32, n: u32, scenario: &str) -> Played {
    let dir = cx.cfg.run_dir().join(format!("s{n}"));
    _ = std::fs::create_dir_all(&dir);
    let seed = cx.cfg.seed + u64::from(n);
    let gaps = cx.farm.coverage.lock().unwrap_or_else(|e| e.into_inner()).gaps(cx.farm.surface);
    let mut rec = Record {
        n,
        scenario: scenario.into(),
        seed,
        vanilla: vanilla_k,
        gaps_before: gaps.len(),
        bots_total: cx.cfg.bots * cx.cfg.groups,
        started: unix_now() - cx.boot_s,
        ..Record::default()
    };
    rec.phases.boot = std::mem::take(&mut cx.boot_s);
    let gap_list: Vec<_> = gaps.iter().take(500).map(|(k, g)| (k.0, k.1.as_str(), g.as_str())).collect();
    _ = std::fs::write(dir.join("gaps.json"), serde_json::to_string_pretty(&gap_list).unwrap_or_default());
    let stub_gaps = gaps
        .iter()
        .filter(|(k, g)| k.0 == CONSOLE && g.as_str() == "console")
        .map(|(k, _)| (k.1.clone(), cx.farm.surface.console_args.get(&k.1).cloned().unwrap_or_default()))
        .collect();
    let plan = bots::Plan {
        scenario,
        seed,
        dir: &dir,
        coverage: &cx.farm.coverage_path,
        map: cx.map,
        rallies: cx.rallies,
        gaps: stub_gaps,
        script: None,
        rally: None,
    };
    let h: &Handle = v;
    let play = || match cx.cfg.segment {
        Some(k) => crate::segments::during(h, n, &dir, Duration::from_secs(u64::from(k)), || bots::run(cx.cfg, &plan)),
        None => bots::run(cx.cfg, &plan),
    };
    let recorded = record_window(h, n, &dir, &mut rec.phases, false, play);
    rec.bot_actions = throughput::count_actions(&dir.join("bots").join("bot.jsonl"));
    rec.vanilla_exceptions = vlog::exceptions_in(&dir);
    let (window, bots, lines) = match recorded {
        Ok(x) => x,
        Err(e) => {
            rec.status = if v.alive() { "setup-failed" } else { "vanilla-died" }.into();
            rec.error = Some(e);
            return Played { rec, dir, lines: Vec::new(), stats: Stats::new() };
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
    let stats = vanilla_stats(cx.farm.surface, &lines, &capture::inbound(&dir.join("tap.jsonl"), window));
    let origin = format!("{}/s{n}", cx.cfg.run);
    rec.new_keys = cx
        .farm
        .with_coverage(|c| c.merge(&stats, &origin))
        .into_iter()
        .map(|k| format!("{}:{}", k.0, k.1))
        .collect();
    Played { rec, dir, lines, stats }
}

/// Per entry: what vanilla did with the window's calls (no verdicts yet).
fn vanilla_stats(surface: &Surface, lines: &[CovLine], inbound: &[(u64, String)]) -> Stats {
    let mut out = Stats::new();
    for l in lines {
        let Some(key) = surface.resolve(l) else { continue };
        let s = out.entry(key).or_default();
        s.exercised += 1;
        match &l.reject {
            None if l.ok => s.count += 1,
            r => *s.rejects.entry(r.clone().unwrap_or_else(|| "?".into())).or_default() += 1,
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
