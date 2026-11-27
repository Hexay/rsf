//! `regress run`: every entry (or the named ones) replayed in parallel, one line each.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::entry::{self, Entry};
use super::outcome::{self, Outcome};
use super::{cache, child, flag, parse_flags, rundir};

/// The pinned window replayed by this binary, as botfarm's `replay::run` does; output in
/// this process's run dir (`rundir.rs`), with ours' draw log `randlog.jsonl` (`replay randdiff`).
pub fn replay(name: &str, e: &Entry) -> Result<Outcome, String> {
    replay_in(name, e, "", "").map(|(o, _)| o)
}

/// A capture's own navmesh (vanilla builds it at boot, not bit-identical across boots): the
/// identity's `.navmesh` copied beside the window, which live animals then use.
pub const WINDOW_NAVMESH: &str = "window.navmesh";

/// The server's live animal AI for a map: build 26139947's prefab data, the entry's
/// [`WINDOW_NAVMESH`] else `out/nav/<map>.navmesh` (tools/map-sav.sh), the install's
/// libRustNative (`RSF_RUSTNATIVE` overrides). The brains' trace goes to `<last>/aitrace.jsonl`
/// (`replay aicmp`).
fn ai_args(map: &str, dir: &std::path::Path, last: &std::path::Path) -> String {
    let own = dir.join(WINDOW_NAVMESH);
    let nav = if own.is_file() { own.display().to_string() } else { format!("out/nav/{}.navmesh", map.trim_end_matches(".map")) };
    let lib = std::env::var("RSF_RUSTNATIVE").unwrap_or_else(|_| "/srv/agents/work/rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so".into());
    let trace = last.join("aitrace.jsonl");
    format!("+rsf.ai data/ai/prefabs-26139947.jsonl +rsf.navmesh {nav} +rsf.rustnative {lib} +rsf.ai.live 1 +rsf.ai.trace {} ", trace.display())
}

/// [`replay`] into the run dir named with `tag` and `server` (`+k v …`) added; also returns the dir.
pub fn replay_in(name: &str, e: &Entry, tag: &str, server: &str) -> Result<(Outcome, PathBuf), String> {
    let dir = entry::store(name);
    let last = dir.join(rundir::name(tag));
    _ = std::fs::remove_dir_all(&last);
    std::fs::create_dir_all(&last).map_err(|err| format!("{}: {err}", last.display()))?;
    super::lease::take(&last)?;
    let mut mods: String = e.replay.moderators.iter().map(|id| format!("+moderatorid {id} ")).collect();
    mods.push_str(&format!("+rsf.randlog {} {server} ", last.join("randlog.jsonl").display()));
    // RSF_REGRESS_LIVE_ANIMALS: a trial of the live AI on every entry
    if e.replay.live_animals || std::env::var_os("RSF_REGRESS_LIVE_ANIMALS").is_some() {
        mods.push_str(&ai_args(&e.replay.map, &dir, &last));
    }
    // RSF_REGRESS_FRAME_GRID: a trial of the frame grid on every entry
    if e.replay.frame_grid || std::env::var_os("RSF_REGRESS_FRAME_GRID").is_some() {
        mods.push_str("+rsf.framegrid 1 ");
    }
    // RSF_REGRESS_SERVER: extra server args on every entry (`+rsf.trace F` for a filtered run)
    if let Ok(s) = std::env::var("RSF_REGRESS_SERVER") {
        mods.push_str(&format!("{s} "));
    }
    for a in &e.replay.server {
        mods.push_str(&format!("{a} "));
    }
    let mut cmd = Command::new(child::self_exe()?);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::arg0(&mut cmd, std::env::current_exe().map_err(|err| err.to_string())?);
    cmd.arg(dir.join("tap.jsonl"))
        .args(["--fast", "--session", "all", "--from-mark", &e.replay.from_mark, "--to-mark", &e.replay.to_mark])
        .arg("--save")
        .arg(dir.join(e.replay.save.as_deref().unwrap_or("window.sav")))
        .arg("--map")
        .arg(dir.join(&e.replay.map))
        .args(["--server", &format!("{mods}+rsf.maxconnectionsperip 64")])
        .arg("--out")
        .arg(&last)
        .env("RSF_COVERAGE", last.join(COVERAGE));
    // RSF_REGRESS_COLLIDERS: a trial library for entries on the default one (a bake change's impact),
    // which includes those that pin the installed colliders5.bin by path.
    let trial = std::env::var("RSF_REGRESS_COLLIDERS").ok();
    let pinned = e.replay.colliders.clone().filter(|c| trial.is_none() || !(c.starts_with("out/physics/") && c.ends_with("/colliders5.bin")));
    if let Some(c) = pinned.or(trial) {
        cmd.args(["--colliders", &c]);
    }
    // RSF_REGRESS_TRUTH: a trial truth dump (a staged truth run's impact before installing it)
    if let Ok(t) = std::env::var("RSF_REGRESS_TRUTH") {
        cmd.args(["--truth", &t]);
    }
    if e.replay.console {
        cmd.arg("--console");
    }
    let end = dir.join(e.replay.save_end.as_deref().unwrap_or(crate::statediff::VANILLA_END));
    if end.exists() {
        cmd.arg("--save-end").arg(end);
        if let Some(m) = &e.replay.save_mark {
            cmd.args(["--save-mark", m]);
        }
    }
    let log_path = last.with_extension("log");
    let log = std::fs::File::create(&log_path).map_err(|err| format!("{}: {err}", log_path.display()))?;
    let err_log = log.try_clone().map_err(|err| err.to_string())?;
    let mut child = cmd.stdin(Stdio::null()).stdout(log).stderr(err_log).spawn().map_err(|err| format!("spawn {}: {err}", cmd.get_program().display()))?;
    let limit = Duration::from_secs(TIMEOUT_S.load(Ordering::Relaxed));
    let Some(status) = child::wait_bounded(&mut child, limit, &log_path).map_err(|err| err.to_string())? else {
        return Err(format!("replay timed out after {} s, killed (see {})", limit.as_secs(), log_path.display()));
    };
    match status.code() {
        Some(0 | 1) => {
            let o = outcome::load(&last.join("report.json"), &super::kicks::keep_and_read_vanilla(&dir, &e.source))?;
            // tmp + rename: parallel agents' runs of this entry may read it meanwhile
            let tmp = dir.join(format!("{COVERAGE}.{}{tag}", std::process::id()));
            if tag.is_empty() && std::fs::copy(last.join(COVERAGE), &tmp).is_ok() {
                _ = std::fs::rename(&tmp, dir.join(COVERAGE));
            }
            Ok((o, last))
        }
        c => Err(format!("replay exit {c:?} (see {})", log_path.display())),
    }
}

/// The `/// port:` tags the replay reached (`rsf_server::probe::write_hits`), kept per entry as
/// `out/regress/<name>/coverage.json` from its newest plain replay (`tools/porttags select`).
pub const COVERAGE: &str = "coverage.json";

/// Per-entry replay limit (`--timeout S`): a hung replay must not hold the gate lock.
pub(super) static TIMEOUT_S: AtomicU64 = AtomicU64::new(600);

pub(super) enum Status {
    Pass,
    Fail,
    Missing,
    Error,
}

pub(super) struct Line {
    status: Status,
    text: String,
    groups: Vec<String>,
}

#[derive(Clone, Copy)]
enum Mode<'a> {
    Check,
    Update,
    Accept(&'a str),
}

fn one(name: &str, mode: Mode, fresh: bool) -> Line {
    let t = Instant::now();
    let fail = |status, text: String| line(status, name, &text);
    let e = match entry::load(name) {
        Ok(e) => e,
        Err(err) => return fail(Status::Error, err),
    };
    if let Err(err) = entry::verify(name, &e) {
        return fail(Status::Missing, format!("{err} (re-pin from {})", e.source));
    }
    let legacy_live = entry::check_live(name, &e).err();
    if let (Some(err), Mode::Accept(_)) = (&legacy_live, mode) {
        return fail(Status::Error, format!("--accept refused: {err}"));
    }
    let key = match cache::key(&e) {
        Ok(k) => k,
        Err(err) => return fail(Status::Error, err),
    };
    let (o, cached, run) = match cache::get(name, &key).filter(|_| !fresh) {
        Some(o) => (o, " cached", String::new()),
        None => match replay_in(name, &e, "", "").and_then(super::sendcount::with_rows) {
            Ok((o, run)) => {
                cache::put(name, &key, &o);
                (o, "", format!(" {}", run.display()))
            }
            Err(err) => return fail(Status::Error, err),
        },
    };
    let (mut worse, better) = outcome::judge(&e.expect, &o);
    worse.extend(super::sendcount::judge(o.sendcounts.rows()));
    let mut note = super::sendcount::note(&o.sendcounts);
    let expect = match mode {
        Mode::Check => None,
        Mode::Update => Some(outcome::tighten(&e.expect, &o)),
        Mode::Accept(reason) => Some(outcome::accept(&e.expect, &o, reason, &worse)),
    };
    if let Some(expect) = expect {
        if let Err(err) = entry::save(name, &Entry { expect, ..e.clone() }) {
            return fail(Status::Error, err);
        }
        if !better.is_empty() {
            note.push_str(&format!(" — tightened: {}", better.join(", ")));
        }
    } else if !better.is_empty() {
        note.push_str(&format!(" — better ({}; --update)", better.join(", ")));
    }
    let accepted = matches!(mode, Mode::Accept(_));
    let status = if worse.is_empty() || accepted { Status::Pass } else { Status::Fail };
    let worse = if accepted && !worse.is_empty() { vec![format!("accepted {}", worse.join("; "))] } else { worse };
    let worse = if worse.is_empty() { String::new() } else { format!(" — WORSE: {}", worse.join("; ")) };
    if let Some(err) = legacy_live {
        note.push_str(&format!(" — WARN: {err}"));
    }
    let groups = o.sendcounts.rows().iter().map(super::sendcount::group).collect();
    Line { groups, ..line(status, name, &format!("{}{worse}{note} [{:.1}s{cached}]{run}", outcome::summary(&o), t.elapsed().as_secs_f64())) }
}

/// `--cached-only`: the names with no cached outcome for this binary (nothing is replayed).
fn uncached(names: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for n in names {
        if !cache::has(n, &cache::key(&entry::load(n)?)?) {
            out.push(n.clone());
        }
    }
    Ok(out)
}

/// Whether `name` has a cached outcome for this binary (`false` when its entry or key doesn't load).
fn cached(name: &str) -> bool {
    entry::load(name).and_then(|e| cache::key(&e)).is_ok_and(|k| cache::has(name, &k))
}

pub(super) fn line(status: Status, name: &str, text: &str) -> Line {
    let label = match status {
        Status::Pass => "PASS",
        Status::Fail => "FAIL",
        Status::Missing => "MISSING",
        Status::Error => "ERROR",
    };
    Line { text: format!("{label:<7} {name:<20} {text}"), status, groups: Vec::new() }
}

/// `Ok(true)` when every entry ran and none got worse.
pub fn run_all(args: &[String]) -> Result<u8, String> {
    let (only, flags) = parse_flags(args, &["update", "fresh", "cached-only"])?;
    let fresh = flag(&flags, "fresh").is_some();
    let mode = match (flag(&flags, "accept"), flag(&flags, "update")) {
        (Some(_), _) if only.is_empty() => return Err("--accept needs the entry names it accepts".into()),
        (Some(reason), _) => Mode::Accept(reason),
        (None, Some(_)) => Mode::Update,
        (None, None) => Mode::Check,
    };
    let j = flag(&flags, "j").map(str::parse).transpose().map_err(|e| format!("-j: {e}"))?;
    let keep = super::keep_flag(&flags)?;
    if let Some(s) = flag(&flags, "timeout") {
        TIMEOUT_S.store(s.parse().map_err(|e| format!("--timeout {s}: {e}"))?, Ordering::Relaxed);
    }
    let all = entry::names()?;
    if let Some(n) = only.iter().find(|n| !all.contains(n) && !entry::toml_path(n).exists()) {
        return Err(format!("no entry {}", entry::toml_path(n).display()));
    }
    let names: Vec<String> = match flag(&flags, "quick") {
        Some(_) if !only.is_empty() => return Err("--quick picks the entries: no names".into()),
        Some(area) => entry::quick(area, &all)?,
        None if only.is_empty() => all,
        None => only.clone(),
    };
    if names.is_empty() {
        println!("regress: no entries in data/regress");
        return Ok(0);
    }
    let t = Instant::now();
    let canary = flag(&flags, "canary").map(|s| if s == "default" { super::canary::DEFAULT } else { s });
    if canary.is_some() && !matches!(mode, Mode::Check) {
        return Err("--canary only checks: no --update/--accept".into());
    }
    if flag(&flags, "cached-only").is_some() {
        let miss = uncached(&names)?;
        if fresh || canary.is_some() || !miss.is_empty() {
            println!("regress: {} of {} entries not cached for this binary (first: {})", miss.len(), names.len(), miss.first().map_or("-", String::as_str));
            return Ok(UNCACHED);
        }
    }
    let held = std::env::var_os(super::slot::GATE_ENV).is_some() || !(fresh || canary.is_some() || names.iter().any(|n| !cached(n)));
    let (jobs, _slot) = super::slot::take(j, held, std::path::Path::new(super::slot::LOCK))?;
    let next = AtomicUsize::new(0);
    let lines = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs.min(names.len()) {
            s.spawn(|| {
                while let Some(n) = names.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let l = match canary {
                        Some(spec) => super::canary::one(n, spec),
                        None => one(n, mode, fresh),
                    };
                    println!("{}", l.text);
                    lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(l);
                }
            });
        }
    });
    let lines = lines.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
    let pruned = super::prune::prune_store(keep);
    let count = |f: fn(&Status) -> bool| lines.iter().filter(|l| f(&l.status)).count();
    let (pass, fail) = (count(|s| matches!(s, Status::Pass)), count(|s| matches!(s, Status::Fail)));
    let (missing, error) = (count(|s| matches!(s, Status::Missing)), count(|s| matches!(s, Status::Error)));
    println!(
        "regress: {pass} pass, {fail} fail, {missing} missing/changed, {error} error of {} in {:.1}s (pruned {pruned} old outputs)",
        lines.len(),
        t.elapsed().as_secs_f64()
    );
    let full = only.is_empty() && flag(&flags, "quick").is_none() && canary.is_none() && missing + error == 0;
    super::sendcount::print_unseen(full, lines.iter().flat_map(|l| &l.groups));
    Ok(u8::from(fail + missing + error > 0))
}

/// `run --cached-only`'s exit code when some entry would need a replay.
pub const UNCACHED: u8 = 3;
