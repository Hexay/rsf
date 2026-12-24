//! Which randomized invoke each of vanilla's DoTick draws belongs to: `Draw::key` of a labelled
//! draw. Reads vanilla's files only, and never adds, drops or moves a draw.
//!
//! DoTick runs its due list in order and draws once per randomized run, after the run's action. So
//! the labels keep the list's order, one draw a run at most, and a run whose next due the log
//! shows owns only a draw that gives that due bit for bit ([`Fire::next`]). DoTick's span also
//! holds action draws the census has no record for, and a listed sender killed earlier in the frame
//! never draws, so either side can have spares. A value alone fits by chance (about 1 in 10,000 for
//! a NetworkPositionTick), so no run is matched on its own: of the labellings that keep these
//! rules, [`align`] takes the one that explains the most runs.
//!
//! Twins, two senders under one key (puzzle resets at one spot), are told apart by nothing in the
//! log: a run of theirs owns only a draw that gives exactly one of the key's later dues, and that no
//! other draw of the frame gives. Any other stays unlabelled, a difference.

use std::collections::{HashMap, HashSet};

use super::census::{DO_TICK, DT, Draw, jitter_key, log_lines};
use crate::entity::invoke_handler::reschedule;
use crate::rand::UnityRandom;

/// One run of a randomized invoke: the rescheduled due before its jitter, and the due vanilla
/// listed at its next run (none: no draw can be checked against it; a twin: each it may be).
struct Fire {
    key: String,
    base: f32,
    random: f32,
    next: Vec<f32>,
    twin: bool,
}

impl Fire {
    fn due(&self, d: &Draw) -> f32 {
        self.base + UnityRandom::from_state(d.s0).range(-self.random, self.random)
    }

    /// Whether draw `k` of the frame's `ticks` can be this run's.
    fn fits(&self, draws: &[Draw], ticks: &[usize], k: usize) -> bool {
        if self.next.is_empty() {
            return true;
        }
        let due = self.due(&draws[ticks[k]]);
        let given = self.next.iter().filter(|&&n| n == due).count();
        given == 1 && (!self.twin || ticks.iter().filter(|&&t| self.due(&draws[t]) == due).count() == 1)
    }
}

/// Each frame's runs of randomized invokes, in list order (InvokeLog lines `f handler index due
/// method target id repeat random where`; the log's first frame lists everything pending).
fn fires(invokes: &str) -> HashMap<i64, Vec<Fire>> {
    let mut runs: HashMap<String, Vec<(i64, f32, f32, f32)>> = HashMap::new();
    let mut order: Vec<(i64, String)> = Vec::new();
    let mut twins: HashSet<String> = HashSet::new();
    let mut first = None;
    for (p, id) in log_lines(invokes) {
        let Ok(f) = p[0].parse::<i64>() else { continue };
        let first = *first.get_or_insert(f);
        let (due, repeat, random) = (p[3].parse::<f32>().unwrap_or(f32::NAN), p[7].parse().unwrap_or(-1.0), p[8].parse().unwrap_or(0.0));
        if repeat < 0.0 || random <= 0.0 {
            continue;
        }
        let key = jitter_key(p[4], id);
        let list = runs.entry(key.clone()).or_default();
        if list.last().is_some_and(|r| r.0 == f) {
            twins.insert(key.clone());
        }
        list.push((f, due, repeat, random));
        if f != first {
            order.push((f, key));
        }
    }
    let mut fires: HashMap<i64, Vec<Fire>> = HashMap::new();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (f, key) in &order {
        let list = &runs[key];
        let i = seen.entry(key).or_insert(0);
        while list[*i].0 != *f {
            *i += 1;
        }
        let (_, due, repeat, random) = list[*i];
        let base = reschedule(*f as f32 * DT, due, repeat);
        // gotcha: repeat 0 (AIDriverUpdateLoop) makes DoTick's `% repeat` NaN: the due stays NaN and it fires every frame
        // gotcha: a next due outside base ± random is a re-registration's (PuzzleReset.ResetTimer), not this draw's
        let twin = twins.contains(key);
        let later = list[*i + 1..].iter().filter(|r| r.0 > *f).take(if twin { usize::MAX } else { 1 });
        let next = later.map(|r| r.1).filter(|n| (base - random..=base + random).contains(n)).collect();
        fires.entry(*f).or_default().push(Fire { key: key.clone(), base, random, next, twin });
        *i += 1;
    }
    fires
}

/// The draw of each of a frame's `n` runs among its `m` draws, both in order: the most checkable
/// runs with a draw, then the most others, then each run's earliest draw.
fn align(n: usize, m: usize, checkable: impl Fn(usize) -> bool, fits: impl Fn(usize, usize) -> bool) -> Vec<Option<usize>> {
    // as many draws as runs and all fit: the only labelling that leaves no run out
    if n == m && (0..n).all(|j| fits(j, j)) {
        return (0..n).map(Some).collect();
    }
    let gain = |j: usize| if checkable(j) { 1u64 << 32 } else { 1 };
    let at = |j: usize, k: usize| j * (m + 1) + k;
    // best[at(j, k)]: the score of runs j.. on draws k..
    let mut best = vec![0u64; (n + 1) * (m + 1)];
    for j in (0..n).rev() {
        for k in (0..m).rev() {
            let skip = best[at(j + 1, k)].max(best[at(j, k + 1)]);
            let take = best[at(j + 1, k + 1)] + gain(j);
            best[at(j, k)] = if take > skip && fits(j, k) { take } else { skip };
        }
    }
    let (mut out, mut j, mut k) = (vec![None; n], 0, 0);
    while j < n && k < m {
        let b = best[at(j, k)];
        if b == best[at(j + 1, k + 1)] + gain(j) && fits(j, k) {
            out[j] = Some(k);
            (j, k) = (j + 1, k + 1);
        } else if b == best[at(j, k + 1)] {
            k += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// Keys each frame's DoTick draws with the randomized invoke each rescheduled (module docs).
pub(super) fn label_jitter(draws: &mut [Draw], invokes: &str) {
    let fires = fires(invokes);
    let mut at = 0;
    while at < draws.len() {
        let f = draws[at].f;
        let end = at + draws[at..].iter().take_while(|d| d.f == f).count();
        let ticks: Vec<usize> = (at..end).filter(|&i| draws[i].site == DO_TICK).collect();
        let fs = fires.get(&f).map_or(&[][..], Vec::as_slice);
        let hit = align(fs.len(), ticks.len(), |j| !fs[j].next.is_empty(), |j, k| fs[j].fits(draws, &ticks, k));
        for (fire, k) in fs.iter().zip(hit) {
            match k {
                Some(k) => draws[ticks[k]].key = fire.key.clone(),
                None => tracing::trace!(target: "lockstep", "label: no draw for {} at {f} (base {}, next {:?})", fire.key, fire.base, fire.next),
            }
        }
        at = end;
    }
}
