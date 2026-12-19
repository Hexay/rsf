//! `regress run`: every entry (or the named ones) replayed in parallel, one line each.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::entry::{self, Entry};
use super::outcome::{self, Outcome};
use super::spawn::{self, COVERAGE};
use super::{cache, child, flag, parse_flags};

/// The pinned window replayed by this binary, as botfarm's `replay::run` does; output in
/// this process's run dir (`rundir.rs`), with ours' draw log `randlog.jsonl` (`replay randdiff`).
pub fn replay(name: &str, e: &Entry) -> Result<Outcome, String> {
    replay_in(name, e, "", "").map(|(o, _)| o)
}

/// [`replay`] into the run dir named with `tag` and `server` (`+k v …`) added; also returns the dir.
pub fn replay_in(name: &str, e: &Entry, tag: &str, server: &str) -> Result<(Outcome, PathBuf), String> {
    let dir = entry::store(name);
    let last = spawn::last(name, tag);
    _ = super::rmguard::remove(&last);
    std::fs::create_dir_all(&last).map_err(|err| format!("{}: {err}", last.display()))?;
    super::lease::take(&last)?;
    let id = cache::binary_id(e)?;
    std::fs::write(last.join(cache::BINARY), id + "\n").map_err(|err| format!("{}: {err}", last.display()))?;
    let log_path = last.with_extension("log");
    let log = std::fs::File::create(&log_path).map_err(|err| format!("{}: {err}", log_path.display()))?;
    let mut cmd = spawn::command(name, e, tag, server, log)?;
    let mut child = cmd.spawn().map_err(|err| format!("spawn {}: {err}", cmd.get_program().display()))?;
    let limit = Duration::from_secs(timeout_for(name));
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

/// Per-entry replay limit (`--timeout S`): a hung replay must not hold the gate lock.
pub(super) static TIMEOUT_S: AtomicU64 = AtomicU64::new(600);

/// `RSF_REGRESS_TIMEOUTS`: a file of `<entry> <seconds>` lines (tools/ab-bytes.sh writes it from recorded
/// durations); a listed entry's limit replaces `--timeout` but never exceeds it; any other keeps it.
pub(super) const TIMEOUTS_ENV: &str = "RSF_REGRESS_TIMEOUTS";

fn timeout_for(name: &str) -> u64 {
    static MAP: std::sync::OnceLock<std::collections::HashMap<String, u64>> = std::sync::OnceLock::new();
    let map = MAP.get_or_init(|| {
        std::env::var_os(TIMEOUTS_ENV)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|s| parse_timeouts(&s))
            .unwrap_or_default()
    });
    limit_in(map, name, TIMEOUT_S.load(Ordering::Relaxed))
}

/// An entry without a listed limit (no wave history, e.g. a new entry) keeps the global `--timeout`, never a floor.
fn limit_in(map: &std::collections::HashMap<String, u64>, name: &str, global: u64) -> u64 {
    map.get(name).map_or(global, |&t| t.min(global))
}

fn parse_timeouts(s: &str) -> std::collections::HashMap<String, u64> {
    s.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let (e, t) = (w.next()?, w.next()?.parse().ok()?);
            (t > 0).then(|| (e.to_string(), t))
        })
        .collect()
}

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
    let key = match cache::key(name, &e) {
        Ok(k) => k,
        Err(err) => return fail(Status::Error, err),
    };
    let (o, cached, run) = match cache::get(name, &key).filter(|_| !fresh && cache::serves(&e)) {
        Some(o) => (o, " cached", String::new()),
        None => match replay_in(name, &e, "", "").and_then(super::sendcount::with_rows) {
            Ok((o, run)) => {
                cache::put(name, &key, &o);
                (o, "", format!(" {}", run.display()))
            }
            Err(err) => return fail(Status::Error, err),
        },
    };
    let (o, recheck) = match mode {
        Mode::Accept(_) => (o, String::new()),
        _ => super::noise::recheck(name, &e, &key, o),
    };
    let (worse, better) = super::noise::judge(&e, &o);
    let mut note = recheck + &super::sendcount::note(&o.sendcounts);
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
        // a key that can't be made (a det entry without its physx child) is uncached, not a failed run
        if !cached(n) {
            out.push(n.clone());
        }
    }
    Ok(out)
}

/// Whether `name` has a cached outcome for this binary that `run` would serve (`false` when its entry or key
/// doesn't load).
fn cached(name: &str) -> bool {
    entry::load(name).is_ok_and(|e| cache::serves(&e) && cache::key(name, &e).is_ok_and(|k| cache::has(name, &k)))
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

#[cfg(test)]
mod timeout_tests {
    #[test]
    fn parse_timeouts_skips_bad_lines() {
        let m = super::parse_timeouts("a 120\nb x\nc 0\n\nd 300 extra\n");
        assert_eq!((m.get("a"), m.get("b"), m.get("c"), m.get("d")), (Some(&120), None, None, Some(&300)));
    }

    #[test]
    fn an_unlisted_entry_keeps_the_global_timeout() {
        let m = super::parse_timeouts("a 120\n");
        assert_eq!((super::limit_in(&m, "a", 600), super::limit_in(&m, "new-det-entry", 600)), (120, 600));
        assert_eq!(super::limit_in(&Default::default(), "new-det-entry", 900), 900, "--timeout still applies");
    }

    #[test]
    fn a_listed_limit_is_never_looser_than_the_global_timeout() {
        let m = super::parse_timeouts("wolves 813\n");
        assert_eq!((super::limit_in(&m, "wolves", 600), super::limit_in(&m, "wolves", 900)), (600, 813));
    }
}
