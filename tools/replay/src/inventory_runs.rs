//! `rsf.pins` `clock_ticks.inventory` for a capture without ClockTap's `inventory` records: every
//! `BasePlayer.InventoryUpdate` run from its probe lines. docs/net/replay/SESSIONS.md § Inventory runs.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};

use rsf_server::entity::invoke_tick::reschedule;

use crate::clock_ticks::{self, ClockTicks, Tick};
use crate::probes::Rec;

const KIND: &str = "inventory";
const RUN: &str = "PlayerInventory.ServerUpdate";
const WAKE: &str = "BasePlayer.EndSleeping";
const SLEEP: &str = "BasePlayer.StartSleeping";
const DEATH: &str = "BasePlayer.OnDied";
/// `InventoryUpdate`'s argument, 0.1f; every other caller passes 0.
const DELTA: &str = "0x3dcccccd";
/// `InvokeRepeating(InventoryUpdate, 1f, 0.1f * Random.Range(0.99f, 1.01f))`.
const FIRST: f32 = 1.0;
const REPEATS: (f32, f32) = (0.1 * 0.99, 0.1 * 1.01);

#[derive(Debug, Clone, PartialEq)]
pub enum Runs {
    /// Userid → its runs' `Time.time`, ascending.
    All(BTreeMap<u64, Vec<f32>>),
    /// So many lines belong to no recorded wake.
    Unexplained(usize),
    /// A wake whose lines fit different runs equally well.
    Ambiguous(u64),
    /// The probe's cap dropped lines.
    Capped,
    NoLine,
    NoClocks,
}

/// Vanilla's frames: each record's capture time and its frame's `Time.time`.
struct Frames {
    seen: Vec<(f64, f32)>,
    times: Vec<f32>,
}

impl Frames {
    fn new(clocks: &[clock_ticks::Rec]) -> Self {
        let mut seen: Vec<(f64, f32)> = clocks.iter().filter(|r| r.clock != "frames").filter_map(|r| Some((r.t, f32::from_bits(r.tt?)))).filter(|s| s.1.is_finite()).collect();
        seen.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut times: Vec<f32> = seen.iter().map(|s| s.1).collect();
        times.sort_by(f32::total_cmp);
        times.dedup();
        Self { seen, times }
    }

    /// The frame of the last record before `t`.
    fn at(&self, t: f64) -> Option<usize> {
        let (_, time) = self.seen[self.seen.partition_point(|s| s.0 <= t).checked_sub(1)?];
        Some(self.first_from(time))
    }

    fn first_from(&self, time: f32) -> usize {
        self.times.partition_point(|&f| f < time)
    }
}

/// Per observed run of `inventory_ticks_by_user` (sends, pins' clock from `origin`), the `Time.time` bits of the frame
/// it went out in: the last clock record's before it.
pub fn send_frames(ticks: &serde_json::Value, clocks: &[clock_ticks::Rec], origin: f64) -> BTreeMap<String, Vec<Option<u32>>> {
    let frames = Frames::new(clocks);
    let of = |t: &serde_json::Value| frames.at(origin + t.as_f64()?).map(|i| frames.times[i].to_bits());
    let by_user = ticks.as_object().into_iter().flatten();
    by_user.map(|(user, l)| (user.clone(), l.as_array().into_iter().flatten().map(of).collect())).collect()
}

/// An `EndSleeping`, by the frame of the record before it, and the last frame its runs can have a line in.
#[derive(Clone, Copy)]
struct Wake {
    user: u64,
    own: usize,
    last: usize,
}

/// The wakes that can have lines. `StartSleeping` cancels the invoke, and on a dead player it runs without
/// reaching `ServerUpdate`; a respawn goes through `StartSleeping`.
fn wakes(recs: &[Rec], frames: &Frames) -> Vec<Wake> {
    let of = |user: u64| recs.iter().filter(move |r| r.user == Some(user) && (r.f == SLEEP || r.f == DEATH));
    let wake = |r: &Rec| {
        let user = r.user?;
        let before = of(user).filter(|e| e.t <= r.t).max_by(|a, b| a.t.total_cmp(&b.t));
        if before.is_some_and(|e| e.f == DEATH) {
            return None;
        }
        let end = of(user).map(|e| e.t).filter(|&t| t > r.t).min_by(f64::total_cmp);
        Some(Wake { user, own: frames.at(r.t)?, last: end.and_then(|t| frames.at(t)).unwrap_or(usize::MAX) })
    };
    recs.iter().filter(|r| r.f == WAKE).filter_map(wake).collect()
}

/// The frames a wake's invoke ran in, by `InvokeHandlerBase.DoTick`, until `last` or one has no line left.
fn chain(frames: &Frames, left: &[u32], last: usize, wake: f32, repeat: f32) -> Vec<usize> {
    let mut due = wake + FIRST;
    let mut ran = Vec::new();
    loop {
        let f = frames.first_from(due);
        if f > last || left.get(f).is_none_or(|&n| n == 0) {
            return ran;
        }
        ran.push(f);
        due = reschedule(frames.times[f], due, repeat);
    }
}

/// The longest chain of a wake; `None` when two different ones are longest.
/// Gotcha: packets are read before the frame's first clock record, so the wake's own frame is
/// `own` or the one after.
fn longest(frames: &Frames, left: &[u32], w: Wake) -> Option<Vec<usize>> {
    let mut best: Vec<usize> = Vec::new();
    let mut tie = false;
    for &wake in frames.times.iter().skip(w.own).take(2) {
        // `time + repeat` rounds to this step, so repeats closer than it run alike.
        let step = (wake.next_up() - wake) / 4.0;
        let mut repeat = REPEATS.0;
        while repeat <= REPEATS.1 {
            let ran = chain(frames, left, w.last, wake, repeat);
            if ran.len() > best.len() {
                (best, tie) = (ran, false);
            } else if ran.len() == best.len() && ran != best {
                tie = true;
            }
            repeat = (repeat + step).max(repeat.next_up());
        }
    }
    (!tie).then_some(best)
}

fn is_run(r: &Rec) -> bool {
    r.f == RUN && r.v.get("delta").and_then(|d| d.as_str()) == Some(DELTA)
}

/// Longest wakes first: each takes its lines away, so a wake that ended early can't live on
/// another's. Every line must be some wake's.
fn runs(recs: &[Rec], clocks: &[clock_ticks::Rec]) -> Runs {
    let frames = Frames::new(clocks);
    if frames.times.is_empty() {
        return Runs::NoClocks;
    }
    if recs.iter().any(|r| r.capped && (r.f == RUN || r.f == WAKE)) {
        return Runs::Capped;
    }
    let mut left = vec![0; frames.times.len()];
    for f in recs.iter().filter(|r| is_run(r)).filter_map(|r| frames.at(r.t)) {
        left[f] += 1;
    }
    if left.iter().all(|&n| n == 0) {
        return Runs::NoLine;
    }
    let mut wakes = wakes(recs, &frames);
    let mut found: BTreeMap<u64, Vec<f32>> = BTreeMap::new();
    loop {
        let chains: Vec<_> = wakes.iter().map(|&w| longest(&frames, &left, w)).collect();
        let length = |c: &Option<Vec<usize>>| c.as_ref().map_or(0, Vec::len);
        let Some(k) = (0..chains.len()).max_by_key(|&k| length(&chains[k])).filter(|&k| length(&chains[k]) > 0) else {
            if let Some(k) = chains.iter().position(Option::is_none) {
                return Runs::Ambiguous(wakes[k].user);
            }
            break;
        };
        let Wake { user, .. } = wakes.swap_remove(k);
        for f in chains.into_iter().nth(k).flatten().unwrap_or_default() {
            left[f] -= 1;
            found.entry(user).or_default().push(frames.times[f]);
        }
    }
    let unexplained: u32 = left.iter().sum();
    if unexplained > 0 {
        return Runs::Unexplained(unexplained as usize);
    }
    found.values_mut().for_each(|r| r.sort_by(f32::total_cmp));
    Runs::All(found)
}

impl std::fmt::Display for Runs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::All(by) => write!(f, "{} runs of {} players, every line explained", by.values().map(Vec::len).sum::<usize>(), by.len()),
            Self::Unexplained(n) => write!(f, "{n} lines belong to no recorded wake, ours' own runs stay"),
            Self::Ambiguous(user) => write!(f, "{user}'s lines fit more than one way, ours' own runs stay"),
            Self::Capped => write!(f, "the probe was capped, ours' own runs stay"),
            Self::NoLine => write!(f, "no probe line, ours' own runs stay"),
            Self::NoClocks => write!(f, "no clock records, ours' own runs stay"),
        }
    }
}

/// The first run line of each frame (`Time.time` bits → pins' clock): a frame's invokes all follow its packets.
fn stamps(recs: &[Rec], clocks: &[clock_ticks::Rec], origin: f64) -> HashMap<u32, f64> {
    let frames = Frames::new(clocks);
    let mut first: HashMap<u32, f64> = HashMap::new();
    for r in recs.iter().filter(|r| is_run(r)) {
        if let Some(f) = frames.at(r.t) {
            let t = first.entry(frames.times[f].to_bits()).or_insert(f64::INFINITY);
            *t = t.min(r.t - origin);
        }
    }
    first
}

/// Sets `inventory` on `ct` when the capture has no records of its own and its lines give the runs; the
/// tap's or the lines', each run gets its own time and the last of the packets `read` before it (pins' clock: [vanilla read it, the
/// replay sends it], ascending).
pub fn pin(ct: &mut ClockTicks<'_>, recs: Option<&[Rec]>, clocks: &[clock_ticks::Rec], origin: f64, read: &[[f64; 2]]) {
    let recs = recs.unwrap_or_default();
    if !clocks.iter().any(|r| r.clock == KIND) {
        let runs = runs(recs, clocks);
        tracing::info!("inventory: {runs}");
        if let Runs::All(by) = runs {
            let stamps = stamps(recs, clocks, origin);
            let tick = |tt: f32| Some(Tick { t: *stamps.get(&tt.to_bits())?, tt: Some(tt.to_bits()), ..Default::default() });
            ct.kinds.insert(KIND, by.into_iter().map(|(u, r)| (u, r.into_iter().filter_map(tick).collect())).collect());
        }
    }
    for run in ct.kinds.get_mut(KIND).into_iter().flat_map(BTreeMap::values_mut).flatten() {
        run.after = read.partition_point(|p| p[0] <= run.t).checked_sub(1).map(|k| read[k][1]);
        run.ran = Some(run.t);
    }
}

/// One line per capture for `replay heartbeat`: what its recording says of the runs.
pub fn describe(recs: &[Rec], clocks: &[clock_ticks::Rec]) -> String {
    if clocks.iter().any(|r| r.clock == KIND) {
        return "recorded by the tap".into();
    }
    runs(recs, clocks).to_string()
}
