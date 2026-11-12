//! A played scenario's replay half, run in the background while its lane plays the next one:
//! the replay against ours, each coverage line's verdict, the verdicts merged, the big files of an
//! uneventful scenario pruned, `s<n>/scenario.json` written.

use std::path::Path;
use std::time::Duration;

use crate::capture::CovLine;
use crate::coverage::Stats;
use crate::farm::Farm;
use crate::replay;
use crate::scenario::{Played, Record};
use crate::segments;
use crate::surface::Surface;
use crate::throughput::{timed, unix_now};

/// Big files of a scenario that neither diverged nor added coverage.
const PRUNE: [&str; 8] = [
    "tap.jsonl",
    "window.navmesh",
    "rand.jsonl",
    "window.sav",
    "replay/ours.jsonl",
    "replay/server.log",
    "replay/pins.json",
    "replay/report.json",
];

/// The end-of-window state (`--save-end`), pruned with [`PRUNE`].
const PRUNE_END_STATE: [&str; 3] = ["window.end.sav", "replay/ours.end.sav", "replay/idmap.json"];

/// Replays `p` (when its bots ran clean) against the world `.map` its vanilla ran, and records it.
pub fn land(farm: &Farm, map: Option<&Path>, p: Played) -> Record {
    let Played { mut rec, dir, lines, mut stats } = p;
    let mut landed = None;
    if rec.status == "ok" {
        let cfg = farm.cfg;
        let job = replay::Job {
            exe: &cfg.exe("replay"),
            dir: &dir,
            n: rec.n,
            map,
            colliders: &cfg.colliders,
            ids: &cfg.ids(),
            timeout: Duration::from_secs(u64::from(cfg.replay_timeout)),
            console: cfg.console,
            probes: cfg.probes.as_deref(),
            seg: None,
        };
        let replayed = timed(&mut rec.phases.replay, || {
            replay::run(&job).and_then(|_| replay::load(&dir.join("replay").join("report.json")))
        });
        match replayed {
            Ok(report) => {
                rec.segments = timed(&mut rec.phases.replay, || segments::replay_all(&job, &report));
                let v = verdict_stats(farm.surface, &lines, &replay::verify(&report, &lines));
                farm.with_coverage(|c| c.add_verdicts(&v));
                for (k, s) in &v {
                    stats.entry(k.clone()).or_default().add(s);
                }
                rec.replay = Some(replay::summarize(&report));
                landed = Some(report);
            }
            Err(e) => {
                rec.status = "replay-failed".into();
                rec.error = Some(e);
            }
        }
    }
    rec.stats = stats.iter().map(|(k, s)| (k.0.to_owned(), k.1.clone(), s.clone())).collect();
    let state_differs = rec.replay.as_ref().is_some_and(|r| r.state_groups > 0);
    rec.kept = rec.status != "ok"
        || rec.diverged()
        || state_differs
        || !rec.new_keys.is_empty()
        || !rec.vanilla_exceptions.is_empty();
    if let (true, Some(report), Some(run)) = (rec.kept, &landed, dir.parent())
        && let Err(e) = timed(&mut rec.phases.replay, || crate::triage_vs::prereplay(farm.cfg, run, rec.n, report))
    {
        eprintln!("s{}: --vs-bin replay: {e}", rec.n);
    }
    let (prune, prune_end) = if rec.kept { (&[][..], &[][..]) } else { (&PRUNE[..], &PRUNE_END_STATE[..]) };
    if let Some(e) = rec.replay.as_mut().map(|r| &mut r.end_save).filter(|e| e.is_object() && !prune_end.is_empty()) {
        e["pruned"] = true.into();
    }
    for f in prune.iter().chain(prune_end) {
        _ = std::fs::remove_file(dir.join(f));
    }
    if !rec.kept {
        segments::prune(&dir);
    }
    rec.ended = unix_now();
    if let Ok(s) = serde_json::to_string_pretty(&rec) {
        _ = std::fs::write(dir.join("scenario.json"), s);
    }
    rec
}

/// Per entry: the window's lines whose replayed action got equal (verified) or different
/// (diverged) responses from ours.
fn verdict_stats(surface: &Surface, lines: &[CovLine], verdicts: &[Option<bool>]) -> Stats {
    let mut out = Stats::new();
    for (l, v) in lines.iter().zip(verdicts) {
        let (Some(v), Some(key)) = (v, surface.resolve(l)) else { continue };
        let s = out.entry(key).or_default();
        if *v {
            s.verified += 1;
        } else {
            s.diverged += 1;
        }
    }
    out
}
