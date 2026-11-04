//! `regress run`: every entry (or the named ones) replayed in parallel, one line each.

use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use super::entry::{self, Entry};
use super::outcome::{self, Outcome};
use super::{DEFAULT_JOBS, flag, parse_flags};

/// The pinned window replayed by this binary, as botfarm's `replay::run` does; output in
/// `out/regress/<name>/last-<pid>/` (per process: parallel agents' runs must not delete each
/// other's output).
pub fn replay(name: &str, e: &Entry) -> Result<Outcome, String> {
    let dir = entry::store(name);
    let last = dir.join(format!("last-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&last);
    std::fs::create_dir_all(&last).map_err(|err| format!("{}: {err}", last.display()))?;
    let mods: String = e.replay.moderators.iter().map(|id| format!("+moderatorid {id} ")).collect();
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.arg(dir.join("tap.jsonl"))
        .args(["--fast", "--session", "all", "--from-mark", &e.replay.from_mark, "--to-mark", &e.replay.to_mark])
        .arg("--save")
        .arg(dir.join("window.sav"))
        .arg("--map")
        .arg(dir.join(&e.replay.map))
        .args(["--server", &format!("{mods}+rsf.maxconnectionsperip 64")])
        .arg("--out")
        .arg(&last);
    if let Some(c) = &e.replay.colliders {
        cmd.args(["--colliders", c]);
    }
    if e.replay.console {
        cmd.arg("--console");
    }
    let end = dir.join(crate::statediff::VANILLA_END);
    if end.exists() {
        cmd.arg("--save-end").arg(end);
    }
    let log_path = last.with_extension("log");
    let log = std::fs::File::create(&log_path).map_err(|err| format!("{}: {err}", log_path.display()))?;
    let err_log = log.try_clone().map_err(|err| err.to_string())?;
    let status = cmd
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(err_log)
        .status()
        .map_err(|err| err.to_string())?;
    match status.code() {
        Some(0 | 1) => outcome::load(&last.join("report.json")),
        c => Err(format!("replay exit {c:?} (see {})", log_path.display())),
    }
}

enum Status {
    Pass,
    Fail,
    Missing,
    Error,
}

struct Line {
    status: Status,
    text: String,
}

#[derive(Clone, Copy)]
enum Mode<'a> {
    Check,
    Update,
    Accept(&'a str),
}

fn one(name: &str, mode: Mode) -> Line {
    let t = Instant::now();
    let fail = |status, text: String| line(status, name, &text);
    let e = match entry::load(name) {
        Ok(e) => e,
        Err(err) => return fail(Status::Error, err),
    };
    if let Err(err) = entry::verify(name, &e) {
        return fail(Status::Missing, format!("{err} (re-pin from {})", e.source));
    }
    let o = match replay(name, &e) {
        Ok(o) => o,
        Err(err) => return fail(Status::Error, err),
    };
    let (worse, better) = outcome::judge(&e.expect, &o);
    let mut note = String::new();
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
            note = format!(" — tightened: {}", better.join(", "));
        }
    } else if !better.is_empty() {
        note = format!(" — better ({}; --update)", better.join(", "));
    }
    let accepted = matches!(mode, Mode::Accept(_));
    let status = if worse.is_empty() || accepted { Status::Pass } else { Status::Fail };
    let worse = if worse.is_empty() || !accepted {
        worse
    } else {
        vec![format!("accepted {}", worse.join("; "))]
    };
    let worse = if worse.is_empty() { String::new() } else { format!(" — WORSE: {}", worse.join("; ")) };
    line(status, name, &format!("{}{worse}{note} [{:.1}s]", outcome::summary(&o), t.elapsed().as_secs_f64()))
}

fn line(status: Status, name: &str, text: &str) -> Line {
    let label = match status {
        Status::Pass => "PASS",
        Status::Fail => "FAIL",
        Status::Missing => "MISSING",
        Status::Error => "ERROR",
    };
    Line { text: format!("{label:<7} {name:<20} {text}"), status }
}

/// `Ok(true)` when every entry ran and none got worse.
pub fn run_all(args: &[String]) -> Result<bool, String> {
    let (only, flags) = parse_flags(args, &["update"])?;
    let mode = match (flag(&flags, "accept"), flag(&flags, "update")) {
        (Some(_), _) if only.is_empty() => return Err("--accept needs the entry names it accepts".into()),
        (Some(reason), _) => Mode::Accept(reason),
        (None, Some(_)) => Mode::Update,
        (None, None) => Mode::Check,
    };
    let jobs = flag(&flags, "j").map_or(Ok(DEFAULT_JOBS), str::parse).map_err(|e| format!("-j: {e}"))?.max(1);
    let all = entry::names()?;
    if let Some(n) = only.iter().find(|n| !all.contains(n)) {
        return Err(format!("no entry {}", entry::toml_path(n).display()));
    }
    let names: Vec<String> = if only.is_empty() { all } else { only };
    if names.is_empty() {
        println!("regress: no entries in data/regress");
        return Ok(true);
    }
    let t = Instant::now();
    let next = AtomicUsize::new(0);
    let lines = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs.min(names.len()) {
            s.spawn(|| {
                while let Some(n) = names.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let l = one(n, mode);
                    println!("{}", l.text);
                    lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(l);
                }
            });
        }
    });
    let lines = lines.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
    let count = |f: fn(&Status) -> bool| lines.iter().filter(|l| f(&l.status)).count();
    let (pass, fail) = (count(|s| matches!(s, Status::Pass)), count(|s| matches!(s, Status::Fail)));
    let (missing, error) = (count(|s| matches!(s, Status::Missing)), count(|s| matches!(s, Status::Error)));
    println!(
        "regress: {pass} pass, {fail} fail, {missing} missing/changed, {error} error of {} in {:.1}s",
        lines.len(),
        t.elapsed().as_secs_f64()
    );
    Ok(fail + missing + error == 0)
}
