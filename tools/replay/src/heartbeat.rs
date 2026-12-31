//! `rsf.pins` `clock_ticks.heartbeat` (rsf_server::sim::heartbeat): the phase of vanilla's 1 s
//! `ServerMgr.DoHeartbeat`, set by the server's start and constant for the run. From its probe lines or
//! vanilla's messages, never by the replay's result. docs/net/replay/SESSIONS.md § Heartbeat phase.

mod resends;
pub mod survey;
#[cfg(test)]
mod tests;

use capdiff::names::Names;
use capdiff::session::Session;
use rsf_server::clocks::grid::half_step;
use serde_json::json;

use crate::clock_ticks::{self, ClockTicks};
use crate::probes::Rec;

const LINES: [&str; 2] = ["ServerMgr.DoHeartbeat", "ItemManager.Heartbeat"];
/// What a [`Phase`] of the messages rests on.
const RESENDS: &str = "resent container";
const PERIOD: f64 = 1.0;

/// A beat fell due in `(from, to]` (seconds on the pins' clock).
#[derive(Debug, Clone, PartialEq)]
struct Bound {
    from: f64,
    to: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// `at`: a beat's time, the middle of the interval of `width` all lines share.
    Lines { at: f64, width: f64, seen: Seen },
    /// The lines' frames share no one phase.
    Disagree(Seen),
    /// One resent container: beside probed phases about one in eight had another cause, two that agree none (`replay heartbeat`).
    LoneResend,
    /// Lines, but none that a frame of the recording places.
    Unusable,
    NoLine,
    NoClocks,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    name: &'static str,
    lines: usize,
    /// How far apart the lines' times are within the period.
    spread: f64,
    /// The longest of the lines' frames: what the spread may be.
    frame: f64,
}

/// Vanilla's frames on the pins' clock, ascending: `anchor` = pins' clock − `Time.time`.
fn frames(clocks: &[clock_ticks::Rec], anchor: f64) -> Vec<f64> {
    let mut f: Vec<f64> = clocks.iter().filter_map(|r| Some(f64::from(f32::from_bits(r.tt?)) + anchor)).filter(|t| t.is_finite()).collect();
    f.sort_by(f64::total_cmp);
    f.dedup();
    f
}

/// The recorded frame before the one that starts at `to` (`stamped`) or holds it.
fn frame_before(frames: &[f64], to: f64, stamped: bool) -> Option<f64> {
    let k = if stamped { frames.partition_point(|&f| f < to).checked_sub(1) } else { frames.partition_point(|&f| f <= to).checked_sub(2) };
    k.map(|k| frames[k])
}

/// The phases (as offsets in `(-1, 0]` from the first bound's `to`) every bound allows: one arc,
/// `(from, to]` with `from` possibly below -1; `None` when there is none, or more than one.
fn agree(bounds: &[Bound]) -> Option<(f64, f64)> {
    let zero = bounds.first()?.to;
    let mut arcs: Vec<(f64, f64)> = vec![(-PERIOD, 0.0)];
    for b in bounds {
        let to = -(zero - b.to).rem_euclid(PERIOD);
        let from = to - (b.to - b.from);
        let allowed = [(from, to), (from + PERIOD, 0.0)];
        arcs = arcs.iter().flat_map(|a| allowed.iter().map(move |b| (a.0.max(b.0), a.1.min(b.1)))).filter(|a| a.0 < a.1).collect();
    }
    arcs.sort_by(|a, b| a.0.total_cmp(&b.0));
    match arcs[..] {
        [one] => Some(one),
        [low, high] if low.0 <= -PERIOD && high.1 >= 0.0 => Some((high.0 - PERIOD, low.1)),
        _ => None,
    }
}

/// The smallest arc of the period that holds every bound's `to`.
fn spread(bounds: &[Bound]) -> f64 {
    let mut at: Vec<f64> = bounds.iter().map(|b| b.to.rem_euclid(PERIOD)).collect();
    at.sort_by(f64::total_cmp);
    let (Some(first), Some(last)) = (at.first(), at.last()) else { return 0.0 };
    let gap = at.windows(2).map(|w| w[1] - w[0]).fold(first + PERIOD - last, f64::max);
    PERIOD - gap
}

/// A line's beat by the records on both sides of it, give or take [`half_step`]. The timer runs before anything a frame records, so the
/// line's frame is the one of the next record, or an earlier one without records.
fn by_records(stamped: &[(f64, f32)], t: f64, anchor: f64) -> Option<Bound> {
    let k = stamped.partition_point(|r| r.0 <= t);
    let (&(_, before), &(_, own)) = (stamped.get(k.checked_sub(1)?)?, stamped.get(k)?);
    (before < own).then(|| Bound { from: f64::from(before) - half_step(before) + anchor, to: f64::from(own) + half_step(own) + anchor })
}

/// The phase all beat lines share: by the records around each, or, where those leave none, by the lines' own
/// times. `ItemManager.Heartbeat` is `DoHeartbeat`'s whole body. Its only other caller is
/// `SaveRestore.ClearMapEntities`, reached only by `SaveRestore.Load`, which `ServerMgr` runs before
/// it starts the timer; so no line before the recording's first frame is used.
fn from_lines(recs: &[Rec], clocks: &[clock_ticks::Rec], origin: f64, anchor: f64) -> Phase {
    // `frames` records are not stamped in their frame.
    let mut stamped: Vec<(f64, f32)> = clocks.iter().filter(|r| r.clock != "frames").filter_map(|r| Some((r.t, f32::from_bits(r.tt?)))).filter(|r| r.1.is_finite()).collect();
    stamped.sort_by(|a, b| a.0.total_cmp(&b.0));
    let unclocked = |r: &Rec| r.game_time().is_none();
    let exact = shared(recs, |r| if unclocked(r) { by_records(&stamped, r.t, anchor) } else { None });
    if matches!(exact, Phase::Lines { .. }) {
        return exact;
    }
    let frames = frames(clocks, anchor);
    shared(recs, |r| {
        let stamp = r.game_time().map(|t| f64::from(t) + anchor);
        let to = stamp.unwrap_or(r.t - origin);
        Some(Bound { from: frame_before(&frames, to, stamp.is_some())?, to })
    })
}

/// The phase the lines `bound` places share.
fn shared(recs: &[Rec], bound: impl Fn(&Rec) -> Option<Bound>) -> Phase {
    let Some(name) = LINES.into_iter().find(|n| recs.iter().any(|r| r.f == *n)) else { return Phase::NoLine };
    of_bounds(name, recs.iter().filter(|r| r.f == name).filter_map(bound).collect())
}

fn of_bounds(name: &'static str, mut bounds: Vec<Bound>) -> Phase {
    bounds.retain(|b| b.to - b.from < PERIOD);
    let Some(first) = bounds.first() else { return Phase::Unusable };
    let frame = bounds.iter().map(|b| b.to - b.from).fold(0.0, f64::max);
    let seen = Seen { name, lines: bounds.len(), spread: spread(&bounds), frame };
    match agree(&bounds) {
        Some((from, to)) => Phase::Lines { at: first.to + f64::midpoint(from, to), width: to - from, seen },
        None => Phase::Disagree(seen),
    }
}

impl std::fmt::Display for Seen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { name, lines, spread, frame } = self;
        match lines {
            1 => write!(f, "1 line, not cross-checked ({name}, frame {frame:.4})"),
            _ => write!(f, "{lines} {name} lines, spread {spread:.4}, longest frame {frame:.4}"),
        }
    }
}

impl std::fmt::Display for Phase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Lines { at, width, seen } => write!(f, "phase {:.4} (width {width:.4}) from {seen}", at.rem_euclid(PERIOD)),
            Self::Disagree(seen) => write!(f, "{seen}: no one phase, ours' own stays"),
            Self::LoneResend => write!(f, "1 {RESENDS}, nothing to check it by, ours' own phase stays"),
            Self::Unusable => write!(f, "no probe line within the recording's frames, ours' own phase stays"),
            Self::NoLine => write!(f, "no probe line, ours' own phase stays"),
            Self::NoClocks => write!(f, "no clock records, ours' own phase stays"),
        }
    }
}

/// `origin` is the pins' clock's 0 on the capture's clock, `wall0` its first frame's time − `Time.time`.
fn phase(recs: &[Rec], clocks: &[clock_ticks::Rec], origin: f64, wall0: Option<f64>) -> Phase {
    let Some(anchor) = wall0.map(|w| w - origin) else { return Phase::NoClocks };
    from_lines(recs, clocks, origin, anchor)
}

/// The phase `sessions`' resent containers share.
fn from_resends<'a>(sessions: impl Iterator<Item = &'a Session>, names: &Names, clocks: &[clock_ticks::Rec], origin: f64, wall0: Option<f64>) -> Phase {
    let Some(anchor) = wall0.map(|w| w - origin) else { return Phase::NoClocks };
    let frames = frames(clocks, anchor);
    let bounds: Vec<Bound> = sessions.flat_map(|s| resends::bounds(s, s.start - origin, anchor, clocks, &frames, names)).collect();
    match bounds.len() {
        0 => Phase::NoLine,
        1 => Phase::LoneResend,
        _ => of_bounds(RESENDS, bounds),
    }
}

/// Sets `heartbeat` on `ct` when the capture's lines give a phase, or else its messages; logs what it rests on.
pub fn pin<'a>(ct: &mut ClockTicks<'_>, recs: Option<&[Rec]>, sessions: impl Iterator<Item = &'a Session>, names: &Names, clocks: &[clock_ticks::Rec], origin: f64, wall0: Option<f64>) {
    let mut phase = phase(recs.unwrap_or_default(), clocks, origin, wall0);
    if !matches!(phase, Phase::Lines { .. }) {
        tracing::info!("heartbeat: {phase}");
        phase = from_resends(sessions, names, clocks, origin, wall0);
    }
    tracing::info!("heartbeat: {phase}");
    if let Phase::Lines { at, .. } = phase {
        ct.set("heartbeat", json!(at));
    }
}
