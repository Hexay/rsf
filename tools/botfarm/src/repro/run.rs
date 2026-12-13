//! `botfarm repro run <script>`: (reset,) save + window of one scripted bot on the warm vanilla,
//! the window replayed against ours, then the divergences and vanilla's rejections printed.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::{State, config};
use crate::capture::CovLine;
use crate::throughput::{Phases, timed};
use crate::{bots, replay, scenario, segments, vlog};

/// Causes printed, most frequent first.
const TOP_CAUSES: usize = 12;

struct Args {
    script: PathBuf,
    reset: bool,
    duration: Option<u32>,
    rally: Option<(f32, f32)>,
    seed: Option<u64>,
    /// Skip `rsf.clearbodies` before the start save: earlier runs' bodies enter it as saved ones.
    keep_bodies: bool,
    probes: Option<PathBuf>,
    /// `--segment K`: vanilla checkpoints every K s inside the window (`segments::during`).
    segment: Option<u32>,
    /// Record the window only: a probe capture reads probe.jsonl, never ours' replay.
    no_replay: bool,
}

fn parse(args: Vec<String>) -> Result<Args, String> {
    let mut a = Args {
        script: PathBuf::new(),
        reset: false,
        duration: None,
        rally: None,
        seed: None,
        keep_bodies: false,
        probes: None,
        segment: None,
        no_replay: false,
    };
    let mut it = args.into_iter();
    while let Some(f) = it.next() {
        match f.as_str() {
            "--reset" => a.reset = true,
            "--keep-bodies" => a.keep_bodies = true,
            "--no-replay" => a.no_replay = true,
            "--rally" => {
                let v = it.next().unwrap_or_default();
                let xz = v.split_once(',').and_then(|(x, z)| Some((x.parse().ok()?, z.parse().ok()?)));
                a.rally = Some(xz.ok_or(format!("--rally wants x,z: {v}"))?);
            }
            "--duration" => a.duration = Some(it.next().and_then(|v| v.parse().ok()).ok_or("--duration wants seconds")?),
            "--seed" => a.seed = Some(it.next().and_then(|v| v.parse().ok()).ok_or("--seed wants a number")?),
            "--probes" => a.probes = Some(it.next().ok_or("--probes wants a probes.toml")?.into()),
            "--segment" => a.segment = Some(it.next().and_then(|v| v.parse().ok()).filter(|k| *k > 0).ok_or("--segment wants seconds > 0")?),
            s if !s.starts_with("--") && a.script.as_os_str().is_empty() => a.script = s.into(),
            other => return Err(format!("unknown repro run argument {other}")),
        }
    }
    if a.script.as_os_str().is_empty() {
        return Err("repro run needs a script file".into());
    }
    Ok(a)
}

/// Outside any window: kills what earlier scripts placed (`entid kill`, which refuses players)
/// and the bots' sleepers (`killplayer`: every join adds a kit, so a kept inventory fills up;
/// the bot then joins dead and respawns).
fn reset(st: &mut State, bots: &[u64]) -> Result<(), String> {
    let mut lines: Vec<String> = st.placed.iter().map(|id| format!("entid kill {id}")).collect();
    lines.extend(bots.iter().map(|id| format!("killplayer {id}")));
    st.handle.console_batch(&lines)?;
    println!("reset: killed {} placed entities and the bot", std::mem::take(&mut st.placed).len());
    Ok(())
}

/// `--probes F`: swaps vanilla's probes in place (`rsf.probes`, PROBES.md § Re-arming) and keeps
/// F as the `up` flag, so ours' replay and later runs use it too.
fn rearm(st: &mut State, probes: &Path) -> Result<(), String> {
    let p = std::path::absolute(probes).map_err(|e| e.to_string())?.display().to_string();
    match st.args.iter().position(|x| x == "--probes") {
        Some(i) if i + 1 < st.args.len() => st.args[i + 1] = p,
        _ => st.args.extend(["--probes".to_owned(), p]),
    }
    let expanded = config(&st.args)?.probes.ok_or("--probes lost")?;
    let expanded = std::path::absolute(expanded).map_err(|e| e.to_string())?;
    // ~24 ms per patched method on vanilla (probes.auto.toml: 1,299 in 31 s), ~130 ms per vector
    // probe (passive capture: 1,533 in 194 s, docs/net/PASSIVE-CAPTURE.md); its "not patched"
    // warnings arrive first under the same Identifier.
    let summary = |m: &str| m.starts_with("rsf.probes: ");
    let reply = st.handle.console_until(&format!("rsf.probes \"{}\"", expanded.display()), summary, Duration::from_secs(2400))?;
    println!("{}", reply.trim());
    if !reply.contains("rsf.probes: unpatched") {
        return Err(format!("vanilla did not re-arm its probes: {}", reply.trim()));
    }
    st.save()
}

/// One past the highest existing `r<N>` under `root`: a new `repro up` restarts the window count
/// (`State::runs`), not the dirs.
fn next_dir(root: &std::path::Path) -> u32 {
    let taken = std::fs::read_dir(root).into_iter().flatten().flatten();
    let max = taken.filter_map(|e| e.file_name().to_str()?.strip_prefix('r')?.parse::<u32>().ok()).max();
    max.map_or(1, |m| m + 1)
}

pub fn run(args: Vec<String>) -> Result<(), String> {
    let total = Instant::now();
    let a = parse(args)?;
    let script = std::path::absolute(&a.script).map_err(|e| e.to_string())?;
    let mut st = State::load()?;
    if !st.alive() {
        return Err(format!("tap-run {} is gone; `botfarm repro down` then `up`", st.pid));
    }
    if let Some(p) = &a.probes {
        rearm(&mut st, p)?;
    }
    let mut cfg = config(&st.args)?;
    cfg.duration = a.duration.unwrap_or(120);
    let reset_s = if a.reset {
        let t = Instant::now();
        reset(&mut st, &cfg.ids())?;
        t.elapsed().as_secs_f64()
    } else {
        0.0
    };
    st.runs += 1;
    let n = st.runs;
    st.save()?;
    let k = next_dir(&cfg.run_dir());
    let dir = cfg.run_dir().join(format!("r{k}"));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let coverage = cfg.root.join("coverage.json");
    let plan = bots::Plan {
        scenario: "auto",
        seed: a.seed.unwrap_or(u64::from(n)),
        dir: &dir,
        coverage: &coverage,
        map: st.map.as_deref(),
        rallies: st.rallies.as_deref(),
        gaps: Vec::new(),
        script: Some(&script),
        rally: a.rally.or_else(|| first_spot(st.rallies.as_deref()?)),
    };
    let mut ph = Phases::default();
    let h = &st.handle;
    let play = || match a.segment {
        Some(k) => segments::during(h, n, &dir, Duration::from_secs(u64::from(k)), || bots::run(&cfg, &plan)),
        None => bots::run(&cfg, &plan),
    };
    let (_, bots, lines) = scenario::record_window(h, n, &dir, &mut ph, a.keep_bodies, play)
        .map_err(|e| if st.alive() { e } else { format!("VANILLA DIED during r{k} ({e}): see {}", st.handle.dir.join("server.log").display()) })?;
    st.placed.extend(placed(&dir.join("bots")));
    st.save()?;
    println!("r{k} (window {n}): {} seed {} — bots {bots}, log {}", script.display(), plan.seed, dir.join("bots/bot.log").display());
    print_vanilla(&dir.join("bots/bot.jsonl"), &lines);
    for x in vlog::exceptions_in(&dir) {
        println!("  vanilla threw: {x}");
    }
    if !st.alive() {
        println!("VANILLA DIED during r{k}: see {}", st.handle.dir.join("server.log").display());
    }
    if a.no_replay {
        println!("time: reset {reset_s:.1}s save {:.1}s play {:.1}s capture {:.1}s — total {:.1}s", ph.save, ph.play, ph.capture, total.elapsed().as_secs_f64());
        return Ok(());
    }
    let job = replay::Job {
        exe: &cfg.exe("replay"),
        dir: &dir,
        n,
        map: st.map.as_deref(),
        colliders: &cfg.colliders,
        ids: &cfg.ids(),
        timeout: Duration::from_secs(u64::from(cfg.replay_timeout)),
        console: cfg.console,
        probes: cfg.probes.as_deref(),
        seg: None,
    };
    let replayed = timed(&mut ph.replay, || {
        replay::run(&job).and_then(|_| replay::load(&dir.join("replay").join("report.json")))
    });
    match replayed {
        Ok(r) => print_replay(&replay::summarize(&r), &dir),
        Err(e) => println!("replay: FAILED {e} (see {})", dir.join("replay.log").display()),
    }
    println!(
        "time: reset {reset_s:.1}s save {:.1}s play {:.1}s capture {:.1}s replay {:.1}s — total {:.1}s",
        ph.save,
        ph.play,
        ph.capture,
        ph.replay,
        total.elapsed().as_secs_f64()
    );
    Ok(())
}

/// The rallies file's best spot: with one group, `rsf-client` would take its last.
fn first_spot(rallies: &Path) -> Option<(f32, f32)> {
    let spots: Vec<(f32, f32)> = serde_json::from_str(&std::fs::read_to_string(rallies).ok()?).ok()?;
    spots.first().copied()
}

fn placed(bots: &Path) -> Vec<u64> {
    let Ok(rd) = std::fs::read_dir(bots) else { return Vec::new() };
    rd.filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("placed-"))
        .filter_map(|e| serde_json::from_str::<Vec<u64>>(&std::fs::read_to_string(e.path()).ok()?).ok())
        .flatten()
        .collect()
}

/// The bot's steps that vanilla answered with a toast, an error or a kick, and the window's
/// rejected RPC/console calls (coverage.jsonl).
fn print_vanilla(bot_jsonl: &Path, lines: &[CovLine]) {
    println!("vanilla:");
    for l in std::fs::read_to_string(bot_jsonl).unwrap_or_default().lines() {
        let Ok(v) = serde_json::from_str::<Value>(l) else { continue };
        let d = &v["detail"];
        let toasts = d["toasts"].as_array().filter(|t| !t.is_empty());
        if v["kind"] == "script" && d["error"].is_null() {
            println!("  {:>6.2} {}", v["t"].as_f64().unwrap_or(0.0), v["action"].as_str().unwrap_or("?"));
        } else if toasts.is_some() || !d["error"].is_null() || !d["kicked"].is_null() {
            let what = toasts.map_or_else(|| d["error"].to_string(), |t| Value::Array(t.clone()).to_string());
            println!("  {:>6.2}   {} {} → {what}", v["t"].as_f64().unwrap_or(0.0), v["kind"].as_str().unwrap_or(""), v["action"].as_str().unwrap_or(""));
        }
    }
    for c in lines.iter().filter(|c| !c.ok) {
        let name = c.name.as_deref().or(c.ty.as_deref()).unwrap_or("?");
        println!("  rejected {} {name}: {}", c.kind, c.reject.as_deref().unwrap_or("?"));
    }
}

fn print_replay(s: &replay::Summary, dir: &Path) {
    println!("replay: {} (report {})", s.totals, dir.join("replay/report.txt").display());
    for c in &s.connections {
        println!(
            "  conn {} user {}: {}/{} actions differ{}{}",
            c.conn,
            c.userid,
            c.differ,
            c.actions,
            c.kicked.as_deref().map(|k| format!(", KICKED {k}")).unwrap_or_default(),
            c.first_divergence.as_deref().map(|d| format!(", first: {d}")).unwrap_or_default(),
        );
    }
    let e = &s.end_save;
    if e.is_object() {
        println!("  end state ({}): vanilla {} ours {} idmap {} {}", e["how"], e["vanilla"], e["ours"], e["idmap"], e["idmap_counts"]);
    }
    let mut causes: Vec<_> = s.causes.iter().collect();
    causes.sort_by_key(|c| std::cmp::Reverse(c.count));
    for c in causes.iter().take(TOP_CAUSES) {
        let ex = c.example.as_ref().map(|e| format!(" (#{} {} @{:.2})", e.n, e.label, e.vanilla_t)).unwrap_or_default();
        println!("  {:>3}× {} {} — {}{ex}", c.count, c.kind, c.target, c.reason);
    }
}
