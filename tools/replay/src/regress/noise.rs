//! Replay noise (docs/net/replay/WIRE-JUDGE.md § Noise): `regress noise` records an entry's payload≠/state≠ spread on
//! one binary; [`recheck`] is the safety net for an entry with none recorded.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use super::entry::{self, Entry, Expect};
use super::outcome::{self, Outcome};
use super::{cache, flag, parse_flags, run, sendcount, slot};

const RUNS: usize = 5;

type Metric = (&'static str, fn(&Outcome) -> u64);

/// Every WORSE reason of `o` (ceilings, then the send-count ratchet) and what got better.
pub(super) fn judge(e: &Entry, o: &Outcome) -> (Vec<String>, Vec<String>) {
    let (mut worse, better) = outcome::judge(&e.expect, o);
    worse.extend(sendcount::judge(o.sendcounts.rows()));
    (worse, better)
}

/// `o` judged; when its only WORSE reasons are +1 rises on metrics without recorded noise, the entry is replayed once
/// more (fresh, same binary). The rerun's outcome stands when it passes (note `— noise: …`); else `o` does (note
/// `— rerun: …`). Returns the outcome to judge and the note.
pub(super) fn recheck(name: &str, e: &Entry, key: &str, o: Outcome) -> (Outcome, String) {
    let (worse, _) = judge(e, &o);
    let rises = outcome::plus_one(&e.expect, &o, &worse);
    if rises.is_empty() {
        return (o, String::new());
    }
    let o2 = match run::replay_in(name, e, "", "").and_then(sendcount::with_rows) {
        Ok((o2, _)) => o2,
        Err(err) => return (o, format!(" — rerun failed: {err}")),
    };
    cache::put(name, key, &o2);
    let (worse2, _) = judge(e, &o2);
    if worse2.is_empty() {
        let now = |k| outcome::now_of(&e.expect, &o2, k).map_or_else(|| "-".to_owned(), |n| n.to_string());
        let rerun: Vec<String> = rises.iter().map(|k| format!("{k} {}", now(k))).collect();
        (o2, format!(" — noise: {}, rerun {}", worse.join("; "), rerun.join(", ")))
    } else {
        (o, format!(" — rerun: {}", worse2.join("; ")))
    }
}

/// `regress noise <entry>… [--runs N] [-j N]`: each entry replayed N (default [`RUNS`]) times, cache bypassed; per payload≠/state≠ the noise
/// becomes max − min and the ceiling the top of the spread (a change logged in `accepted`). Every run over the old
/// ceiling + noise is a real rise: that entry is refused, nothing written.
pub(super) fn record(args: &[String]) -> Result<u8, String> {
    let (names, flags) = parse_flags(args, &[])?;
    if names.is_empty() {
        return Err("noise needs the entry names".into());
    }
    let j = flag(&flags, "j").map(str::parse).transpose().map_err(|e| format!("-j: {e}"))?;
    let mut entries = Vec::new();
    for n in &names {
        let e = entry::load(n)?;
        entry::verify(n, &e).map_err(|err| format!("{n}: {err}"))?;
        if e.expect.min_det_prefix.is_some() {
            return Err(format!("{n}: a det entry is judged by its prefix alone: no noise"));
        }
        entries.push(e);
    }
    let (jobs, _slot) = slot::take(j, std::env::var_os(slot::GATE_ENV).is_some(), std::path::Path::new(slot::LOCK))?;
    let n_runs = flag(&flags, "runs").map_or(Ok(RUNS), str::parse).map_err(|e| format!("--runs: {e}"))?;
    if n_runs < 2 {
        return Err("--runs: a spread needs 2 runs or more".into());
    }
    let runs: Vec<(usize, usize)> = (0..names.len()).flat_map(|i| (0..n_runs).map(move |k| (i, k))).collect();
    let next = AtomicUsize::new(0);
    let got = Mutex::new(vec![Vec::new(); names.len()]);
    std::thread::scope(|s| {
        for _ in 0..jobs.min(runs.len()) {
            s.spawn(|| {
                while let Some(&(i, k)) = runs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let r = run::replay_in(&names[i], &entries[i], &format!("-noise{k}"), "").map(|(o, _)| o);
                    got.lock().unwrap_or_else(PoisonError::into_inner)[i].push(r);
                }
            });
        }
    });
    let got = got.into_inner().unwrap_or_else(PoisonError::into_inner);
    let mut bad = 0;
    for ((n, e), rs) in names.iter().zip(&entries).zip(got) {
        let done = rs.into_iter().collect::<Result<Vec<_>, _>>().and_then(|os| spread(&e.expect, &os)).and_then(|(expect, text)| {
            entry::save(n, &Entry { expect, ..e.clone() })?;
            Ok(text)
        });
        match done {
            Ok(text) => println!("NOISE   {n:<20} {text}"),
            Err(err) => {
                bad += 1;
                println!("ERROR   {n:<20} {err}");
            }
        }
    }
    println!("regress noise: {} recorded, {bad} error of {} ({n_runs} runs each)", names.len() - bad, names.len());
    Ok(u8::from(bad > 0))
}

fn show(c: Option<u64>) -> String {
    c.map_or_else(|| "unchecked".to_owned(), |c| c.to_string())
}

/// `e` after the runs `os` (see [`record`]) and a one-line account.
fn spread(e: &Expect, os: &[Outcome]) -> Result<(Expect, String), String> {
    let mut t = e.clone();
    let (mut text, mut log) = (Vec::new(), Vec::new());
    for (k, ceil, noise) in [("payload≠", &mut t.max_payload_diffs, &mut t.noise_payload), ("state≠", &mut t.max_state_diffs, &mut t.noise_state)] {
        let vals: Vec<u64> = os.iter().filter_map(|o| outcome::now_of(e, o, k)).collect();
        let (Some(&lo), Some(&hi)) = (vals.iter().min(), vals.iter().max()) else { continue };
        let runs = vals.iter().map(u64::to_string).collect::<Vec<_>>().join("/");
        if vals.len() < os.len() {
            return Err(format!("{k} measured in only some runs ({runs})"));
        }
        if let Some(c) = *ceil
            && lo > c + *noise
        {
            return Err(format!("{k} {runs}: every run over ceiling {c}: a real rise, not noise"));
        }
        let was = *ceil;
        *noise = hi - lo;
        *ceil = was.map(|_| hi);
        text.push(format!("{k} {runs} noise {} ceiling {}→{}", hi - lo, show(was), show(*ceil)));
        if was != *ceil {
            log.push(format!("regress noise: {k} {runs} over {} runs, ceiling {}→{hi}", os.len(), show(was)));
        }
    }
    let fixed: [Metric; 4] = [("differ", |o| o.differ), ("unmapped", |o| o.unmapped), ("kicked", |o| o.kicked), ("probes≠", |o| o.unequal_probes)];
    for (k, f) in fixed {
        let (lo, hi) = (os.iter().map(f).min(), os.iter().map(f).max());
        if lo != hi {
            text.push(format!("WARN {k} {}-{} moves too (no noise kept for it)", lo.unwrap_or(0), hi.unwrap_or(0)));
        }
    }
    t.accepted.extend(log);
    Ok((t, text.join("; ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pay(n: u64) -> Outcome {
        Outcome { payload_diffs: Some(n), state_diffs: Some(7), ..Outcome::default() }
    }

    fn ceil(payload: u64, noise: u64) -> Expect {
        Expect { max_payload_diffs: Some(payload), max_state_diffs: Some(7), noise_payload: noise, ..Expect::default() }
    }

    #[test]
    fn noise_is_the_spread_and_the_ceiling_its_top() -> Result<(), String> {
        let (t, text) = spread(&ceil(152, 0), &[pay(153), pay(153), pay(152)])?;
        assert_eq!((t.max_payload_diffs, t.noise_payload, t.max_state_diffs, t.noise_state), (Some(153), 1, Some(7), 0));
        assert_eq!(t.accepted, ["regress noise: payload≠ 153/153/152 over 3 runs, ceiling 152→153"]);
        assert!(text.starts_with("payload≠ 153/153/152 noise 1 ceiling 152→153; state≠ 7/7/7 noise 0"), "{text}");
        let (t, _) = spread(&ceil(87, 0), &[pay(87), pay(87), pay(87)])?;
        assert_eq!((t.max_payload_diffs, t.noise_payload, t.accepted.len()), (Some(87), 0, 0));
        Ok(())
    }

    #[test]
    fn every_run_over_the_ceiling_is_a_real_rise() {
        assert!(spread(&ceil(46, 0), &[pay(48), pay(47), pay(47)]).is_err());
        assert!(spread(&ceil(46, 1), &[pay(47), pay(47), pay(47)]).is_ok(), "within the old noise");
    }

    #[test]
    fn a_moving_fixed_metric_is_warned_not_kept() -> Result<(), String> {
        let (_, text) = spread(&ceil(5, 0), &[pay(5), Outcome { differ: 2, ..pay(5) }, pay(5)])?;
        assert!(text.contains("WARN differ 0-2 moves too"), "{text}");
        Ok(())
    }
}
