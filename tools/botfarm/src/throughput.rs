//! Throughput: wall time by phase, bot actions per bot-second, verified actions and new coverage
//! per wall minute — per scenario and over the run (report.md § Throughput, summary.json
//! `throughput`), so a slowdown shows up as a number.

use std::fmt::Write;
use std::path::Path;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::scenario::Record;

/// Wall seconds a scenario spent per phase; `boot` is the vanilla boot that preceded it, if any.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Phases {
    pub boot: f64,
    /// `server.save` and the `.sav` copy.
    pub save: f64,
    /// The bots' run.
    pub play: f64,
    /// Markers, the mod's flush and the slices.
    pub capture: f64,
    pub replay: f64,
}

impl Phases {
    pub fn wall(&self) -> f64 {
        self.boot + self.save + self.play + self.capture + self.replay
    }

    fn add(&mut self, o: &Phases) {
        self.boot += o.boot;
        self.save += o.save;
        self.play += o.play;
        self.capture += o.capture;
        self.replay += o.replay;
    }
}

/// Runs `f`, adding its wall time to `slot`.
pub fn timed<T>(slot: &mut f64, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let r = f();
    *slot += t.elapsed().as_secs_f64();
    r
}

pub fn unix_now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// Kinds of bot.jsonl lines that sent a game action (setup, walks and template markers don't).
const ACTION_KINDS: [&str; 5] = ["rpc", "console", "invalid_far", "invalid_wrong", "mutate"];

/// Game actions the bots logged in `bot.jsonl`.
pub fn count_actions(bot_jsonl: &Path) -> usize {
    let Ok(s) = std::fs::read_to_string(bot_jsonl) else { return 0 };
    s.lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|v| v["kind"].as_str().is_some_and(|k| ACTION_KINDS.contains(&k)))
        .count()
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Throughput {
    pub scenarios: usize,
    pub phases: Phases,
    /// First start to last landing; the phases' sum when a record has no span (older runs).
    /// Lanes and the replay pipeline overlap phases, so this is below `phases.wall()`.
    pub wall_s: f64,
    pub bot_actions: usize,
    /// Bot actions per bot per second of play.
    pub actions_per_bot_s: f64,
    /// Coverage lines whose replayed action got equal responses from ours.
    pub verified: u64,
    pub verified_per_min: f64,
    pub replayed_actions: usize,
    pub new_entries: usize,
    pub new_entries_per_min: f64,
}

fn per_min(n: f64, secs: f64) -> f64 {
    if secs > 0.0 { 60.0 * n / secs } else { 0.0 }
}

fn verified(r: &Record) -> u64 {
    r.stats.iter().map(|(_, _, s)| s.verified).sum()
}

fn replayed(r: &Record) -> usize {
    r.replay.as_ref().map_or(0, |x| x.connections.iter().map(|c| c.actions).sum())
}

pub fn of(records: &[Record]) -> Throughput {
    let mut t = Throughput { scenarios: records.len(), ..Throughput::default() };
    let mut bot_seconds = 0.0;
    for r in records {
        t.phases.add(&r.phases);
        t.bot_actions += r.bot_actions;
        bot_seconds += f64::from(r.bots_total) * r.phases.play;
        t.verified += verified(r);
        t.replayed_actions += replayed(r);
        t.new_entries += r.new_keys.len();
    }
    t.wall_s = if records.iter().all(|r| r.ended > 0.0) && !records.is_empty() {
        let first = records.iter().map(|r| r.started).fold(f64::INFINITY, f64::min);
        let last = records.iter().map(|r| r.ended).fold(0.0, f64::max);
        last - first
    } else {
        t.phases.wall()
    };
    t.actions_per_bot_s = if bot_seconds > 0.0 { t.bot_actions as f64 / bot_seconds } else { 0.0 };
    t.verified_per_min = per_min(t.verified as f64, t.wall_s);
    t.new_entries_per_min = per_min(t.new_entries as f64, t.wall_s);
    t
}

pub fn md(md: &mut String, records: &[Record]) {
    let t = of(records);
    let p = &t.phases;
    let busy = p.wall();
    let pct = |x: f64| if busy > 0.0 { 100.0 * x / busy } else { 0.0 };
    _ = write!(
        md,
        "\n## Throughput\n\n{:.0} s wall over {} scenarios ({:.0} s of phases, lanes and replays overlapping): \
         boot {:.0} s ({:.0}%), save {:.0} s ({:.0}%), \
         play {:.0} s ({:.0}%), capture {:.0} s ({:.0}%), replay {:.0} s ({:.0}%).\n\n\
         | | bot actions | per bot-second | replayed actions | verified | verified / min | new entries / min |\n|---|---|---|---|---|---|---|\n\
         | **run** | {} | {:.2} | {} | {} | {:.1} | {:.2} |\n",
        t.wall_s,
        t.scenarios,
        busy,
        p.boot,
        pct(p.boot),
        p.save,
        pct(p.save),
        p.play,
        pct(p.play),
        p.capture,
        pct(p.capture),
        p.replay,
        pct(p.replay),
        t.bot_actions,
        t.actions_per_bot_s,
        t.replayed_actions,
        t.verified,
        t.verified_per_min,
        t.new_entries_per_min,
    );
    for r in records {
        let one = of(std::slice::from_ref(r));
        _ = writeln!(
            md,
            "| s{} ({} bots, {:.0} s) | {} | {:.2} | {} | {} | {:.1} | {:.2} |",
            r.n,
            r.bots_total,
            one.wall_s,
            one.bot_actions,
            one.actions_per_bot_s,
            one.replayed_actions,
            one.verified,
            one.verified_per_min,
            one.new_entries_per_min
        );
    }
}
