//! Segmented windows (`--segment K`, docs/net/BOTFARM-RUN.md § Segments; rationale
//! research/divergence-tooling.md § 1). While the bots play, vanilla saves every K s: boundary k
//! is `rsf.mark segend-<n>-<k>`, `server.save` → `s<n>/seg-<k>.sav`, `rsf.mark seg-<n>-<k>` (one
//! RCON batch). Each segment then replays from vanilla's own save at its start to the next
//! boundary, with its own end-state diff, so an early divergence cannot cascade into later ones.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::handle::Handle;
use crate::proc::{self, Outcome};
use crate::replay::{self, Job};
use crate::scenario::Record;

/// Boundaries vanilla saved, in `s<n>/segments.json`.
const FILE: &str = "segments.json";

/// A replay's window: marks and saves (`replay::command`).
#[derive(Debug, Clone)]
pub struct Seg {
    pub from: String,
    pub to: String,
    pub save: String,
    pub save_end: String,
    pub save_mark: Option<String>,
}

impl Seg {
    pub fn whole(n: u32) -> Self {
        Self { from: format!("start-{n}"), to: format!("end-{n}"), save: "window.sav".into(), save_end: "window.end.sav".into(), save_mark: None }
    }
}

fn sav(k: usize) -> String {
    format!("seg-{k}.sav")
}

/// Saves every `every` while `play` runs; the boundaries saved go to `dir/segments.json`.
pub fn during<T>(v: &Handle, n: u32, dir: &Path, every: Duration, play: impl FnOnce() -> T) -> T {
    let done = AtomicBool::new(false);
    let (r, ks) = std::thread::scope(|s| {
        let saver = s.spawn(|| {
            let mut ks = Vec::new();
            let mut next = Instant::now() + every;
            for k in 1.. {
                while Instant::now() < next {
                    if done.load(Ordering::Relaxed) {
                        return ks;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                let (end, start) = (format!("rsf.mark segend-{n}-{k}"), format!("rsf.mark seg-{n}-{k}"));
                if let Err(e) = v.save_around(&[&end], &[&start], &dir.join(sav(k))) {
                    eprintln!("botfarm: s{n} segment save {k}: {e}; no more segments");
                    return ks;
                }
                ks.push(k);
                next += every;
            }
            ks
        });
        let r = play();
        done.store(true, Ordering::Relaxed);
        (r, saver.join().unwrap_or_default())
    });
    _ = std::fs::write(dir.join(FILE), serde_json::to_string(&ks).unwrap_or_default());
    r
}

/// The window's segments from `dir/segments.json`; `None` without one.
pub fn plan(n: u32, dir: &Path) -> Option<Vec<Seg>> {
    let ks: Vec<usize> = serde_json::from_str(&std::fs::read_to_string(dir.join(FILE)).ok()?).ok()?;
    let whole = Seg::whole(n);
    let mut out = Vec::new();
    let mut from = (whole.from.clone(), whole.save.clone());
    for k in ks {
        let end = format!("segend-{n}-{k}");
        out.push(Seg { from: from.0, to: end.clone(), save: from.1, save_end: sav(k), save_mark: Some(end) });
        from = (format!("seg-{n}-{k}"), sav(k));
    }
    out.push(Seg { from: from.0, to: whole.to, save: from.1, save_end: whole.save_end, save_mark: Some(format!("save-end-{n}")) });
    Some(out)
}

/// An uneventful scenario's segment saves and replays (land.rs `PRUNE`).
pub fn prune(dir: &Path) {
    _ = std::fs::remove_dir_all(dir.join("replay-seg"));
    for e in std::fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok) {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("seg-") && name.ends_with(".sav") {
            _ = std::fs::remove_file(e.path());
        }
    }
}

/// Segment `k`'s replay output.
pub fn out_dir(sdir: &Path, k: usize) -> PathBuf {
    sdir.join("replay-seg").join(k.to_string())
}

/// One segment's replay boiled down, beside the whole window's replay over the same span.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SegResult {
    pub k: usize,
    pub from: String,
    pub to: String,
    /// Unix seconds on the tap clock.
    pub span: (f64, f64),
    pub actions: usize,
    pub differ: usize,
    pub unmapped: usize,
    pub kicked: usize,
    pub first_divergence: Option<String>,
    /// End-state: differing entities, and the first group (`prefab path`).
    pub state_differ: u64,
    pub first_state: Option<String>,
    /// The unsegmented replay's actions (and differing ones) inside `span`.
    pub whole_actions: usize,
    pub whole_differ: usize,
    /// Differing actions in the segment's first [`HEAD`] s.
    #[serde(default)]
    pub head_differ: usize,
    pub error: Option<String>,
}

/// Replays every segment of `job`'s window, one after another, into [`out_dir`].
pub fn replay_all(job: &Job, whole: &Value) -> Vec<SegResult> {
    let Some(segs) = plan(job.n, job.dir) else { return Vec::new() };
    segs.iter()
        .enumerate()
        .map(|(k, s)| {
            let out = out_dir(job.dir, k);
            let mut r = SegResult { k, from: s.from.clone(), to: s.to.clone(), ..SegResult::default() };
            let ran = std::fs::create_dir_all(&out).map_err(|e| e.to_string()).and_then(|()| {
                let mut cmd = replay::command(&Job { seg: Some(s), ..*job }, &out);
                match proc::run_logged(&mut cmd, &out.with_extension("log"), job.timeout) {
                    Outcome::Exited(0 | 1) => replay::load(&out.join("report.json")),
                    o => Err(format!("replay {o}")),
                }
            });
            replay::drop_bulky(&out);
            match ran {
                Ok(rep) => fill(&mut r, &rep, whole),
                Err(e) => r.error = Some(e),
            }
            r
        })
        .collect()
}

/// report.md § Segments: per segment index, the segment replays' differing-action rate beside the
/// unsegmented replay's over the same spans (a rate that climbs only in the latter is cascade).
pub fn md(md: &mut String, records: &[Record]) {
    let with: Vec<&Record> = records.iter().filter(|r| !r.segments.is_empty()).collect();
    if with.is_empty() {
        return;
    }
    // [windows, actions, differ, head differ, whole actions, whole differ, state differ]
    let mut by_k: BTreeMap<usize, [u64; 7]> = BTreeMap::new();
    for s in with.iter().flat_map(|r| &r.segments).filter(|s| s.error.is_none()) {
        let e = by_k.entry(s.k).or_default();
        for (i, v) in [1, s.actions, s.differ, s.head_differ, s.whole_actions, s.whole_differ, s.state_differ as usize].into_iter().enumerate() {
            e[i] += v as u64;
        }
    }
    let pct = |d: u64, a: u64| if a == 0 { "-".into() } else { format!("{:.1}%", 100.0 * d as f64 / a as f64) };
    md.push_str("\n## Segments\n\nEach segment replayed from vanilla's save at its start (`--segment`), beside the unsegmented replay's actions in the same span; \
        `first 2 s` = differing actions right after the segment's re-sync.\n\n\
        | segment | windows | actions | differ | rate | first 2 s | unsegmented actions | differ | rate | state differ |\n|---|---|---|---|---|---|---|---|---|---|\n");
    for (k, e) in &by_k {
        _ = writeln!(md, "| {k} | {} | {} | {} | {} | {} | {} | {} | {} | {} |", e[0], e[1], e[2], pct(e[2], e[1]), e[3], e[4], e[5], pct(e[5], e[4]), e[6]);
    }
    md.push_str("\n| scenario | first divergent segment | differ per segment | first state diff per segment |\n|---|---|---|---|\n");
    for r in with {
        let first = r.segments.iter().find(|s| s.differ > 0 || s.state_differ > 0).map_or("-".into(), |s| s.k.to_string());
        let per = r.segments.iter().map(|s| s.error.as_ref().map_or(format!("{}/{}", s.differ, s.actions), |_| "err".into())).collect::<Vec<_>>().join(" ");
        let st = r.segments.iter().map(|s| s.first_state.as_deref().unwrap_or("-")).collect::<Vec<_>>().join("; ");
        _ = writeln!(md, "| s{} | {first} | {per} | {} |", r.n, st.replace('|', "\\|"));
    }
}

/// Re-reads every scenario's segment reports into its scenario.json (`botfarm report`), so a
/// summary change needs no replays.
pub fn refresh(run_dir: &Path) {
    for mut rec in crate::report::records(run_dir).into_iter().filter(|r| !r.segments.is_empty()) {
        let sdir = run_dir.join(format!("s{}", rec.n));
        let Ok(whole) = replay::load(&sdir.join("replay").join("report.json")) else { continue };
        for s in &mut rec.segments {
            if let Ok(rep) = replay::load(&out_dir(&sdir, s.k).join("report.json")) {
                fill(s, &rep, &whole);
            }
        }
        if let Ok(s) = serde_json::to_string_pretty(&rec) {
            _ = std::fs::write(sdir.join("scenario.json"), s);
        }
    }
}

fn fill(r: &mut SegResult, rep: &Value, whole: &Value) {
    let w = &rep["window"];
    r.span = (w["start"].as_f64().unwrap_or(0.0), w["end"].as_f64().unwrap_or(f64::INFINITY));
    let s = replay::summarize(rep);
    r.actions = s.connections.iter().map(|c| c.actions).sum();
    r.differ = s.connections.iter().map(|c| c.differ).sum();
    r.unmapped = rep["totals"]["unmapped"].as_u64().unwrap_or(0) as usize;
    r.kicked = s.connections.iter().filter(|c| c.kicked.is_some()).count();
    r.first_divergence = s.connections.iter().find_map(|c| c.first_divergence.clone());
    r.state_differ = rep["state"]["totals"]["differ"].as_u64().unwrap_or(0);
    r.first_state = rep["state"]["groups"].get(0).map(|g| format!("{} {}", g["prefab"].as_str().unwrap_or("?"), g["path"].as_str().unwrap_or("?")));
    (r.whole_actions, r.whole_differ) = replay::count_in(whole, r.span);
    r.head_differ = replay::count_in(rep, (r.span.0, r.span.0 + HEAD)).1;
}

/// Seconds after a segment's start whose divergences are mostly the re-sync's own (players
/// rejoining from the save: team info, held items, container updates).
const HEAD: f64 = 2.0;
