//! The phase of vanilla's per-player updates for one connection (rsf_server::entity::admission,
//! `rsf.pins` `update_phases_by_user`): its queued `Entities` go out every 125 ms at the player's
//! own offset, which `lastPlayerTick` drew with `Random.Range`, so the sends cluster on one phase
//! (immediate updates scatter around it). The phase drifts against the tap clock (~18 ms over
//! 270 s in the M5 capture), so it is read per chunk: `[from, phase]` segments.
//! `update_flushes_by_user`: the send frames on that phase, each `[first, last]` send: the frames
//! vanilla's updates flushed in, which the phase alone places only to a frame or so.

use std::collections::BTreeMap;

use rsf_net::{Direction, Packet};

use crate::group::Group;
use crate::plan::{Life, Plan};

/// Vanilla's per-player update period: every second `serverTickInterval` (1/16 s).
const PERIOD: f64 = 0.125;
/// Sends this close together are one frame's.
const FRAME: f64 = 0.004;
/// Half-width of the peak window, ms.
const PEAK: i32 = 2;
/// Fewest send frames to trust a chunk's peak.
const MIN_FRAMES: usize = 8;
/// Seconds per segment.
const CHUNK: f64 = 10.0;

type ByUser = BTreeMap<String, Vec<[f64; 2]>>;

/// `update_phases_by_user` and `update_flushes_by_user` of one replayed life, on the life's clock
/// (FinishLoading = 0).
pub fn by_user_of_life(plan: &Plan, life: &Life) -> (ByUser, ByUser) {
    let (segs, flushes) = segments(plan, life.finish_loading, life.end, -life.finish_loading);
    let user = plan.session.userid.to_string();
    let one = |v: Vec<[f64; 2]>| (!v.is_empty()).then(|| (user.clone(), v)).into_iter().collect();
    (one(segs), one(flushes))
}

/// `update_phases_by_user` and `update_flushes_by_user` of a group, on the pins' clock, a user's
/// sessions in order.
pub fn by_user_of_group(g: &Group) -> (ByUser, ByUser) {
    let (mut phases, mut flushes): (ByUser, ByUser) = Default::default();
    for m in &g.members {
        let shift = m.unix(0.0) - g.origin();
        let (segs, fl) = segments(&m.plan, m.life.finish_loading, m.life.end, shift);
        let user = m.plan.session.userid.to_string();
        phases.entry(user.clone()).or_default().extend(segs);
        flushes.entry(user).or_default().extend(fl);
    }
    for out in [&mut phases, &mut flushes] {
        out.retain(|_, s| !s.is_empty());
        for segs in out.values_mut() {
            segs.sort_by(|a, b| a[0].total_cmp(&b[0]));
        }
    }
    (phases, flushes)
}

/// Per `CHUNK` of the sends between session seconds `from` and `to`, `[chunk start, phase]`, and
/// the chunk's send frames on that phase (`[first, last]` send), on a clock where session time `t`
/// reads `t + shift`; chunks with too few sends are left out.
fn segments(plan: &Plan, from: f64, to: f64, shift: f64) -> (Vec<[f64; 2]>, Vec<[f64; 2]>) {
    let mut frames: Vec<[f64; 2]> = Vec::new();
    for p in plan.session.packets.iter().filter(|p| p.t >= from && p.t <= to) {
        let (Direction::ServerToClient, Some(Packet::Entities(_))) = (p.dir, &p.packet) else {
            continue;
        };
        match frames.last_mut() {
            Some(f) if p.t - f[1] <= FRAME => f[1] = p.t,
            _ => frames.push([p.t, p.t]),
        }
    }
    let (mut out, mut flushes) = (Vec::new(), Vec::new());
    let mut start = from;
    while start < to {
        let chunk: Vec<[f64; 2]> = frames.iter().filter(|f| f[0] >= start && f[0] < start + CHUNK).map(|f| [f[0] + shift, f[1] + shift]).collect();
        let firsts: Vec<f64> = chunk.iter().map(|f| f[0]).collect();
        if let Some(p) = phase(&firsts) {
            out.push([start + shift, p]);
            flushes.extend(chunk.into_iter().filter(|f| off(f[0], p).abs() <= near()));
        }
        start += CHUNK;
    }
    (out, flushes)
}

/// `t`'s offset from phase `p`, seconds in `[-PERIOD/2, PERIOD/2)`.
fn off(t: f64, p: f64) -> f64 {
    (t.rem_euclid(PERIOD) - p + PERIOD / 2.0).rem_euclid(PERIOD) - PERIOD / 2.0
}

/// How far from the peak a send frame is still on it, seconds.
fn near() -> f64 {
    f64::from(PEAK + 1) / 1000.0
}

/// The peak phase (seconds in `[0, PERIOD)`) of send times, refined by the median of the sends
/// near it; `None` with too few.
fn phase(frames: &[f64]) -> Option<f64> {
    if frames.len() < MIN_FRAMES {
        return None;
    }
    let ms = |t: f64| (t.rem_euclid(PERIOD) * 1000.0) as i32;
    let mut hist = [0usize; 125];
    for &t in frames {
        hist[ms(t).clamp(0, 124) as usize] += 1;
    }
    let around = |b: i32| (-PEAK..=PEAK).map(|d| hist[(b + d).rem_euclid(125) as usize]).sum::<usize>();
    let peak = f64::from((0..125).max_by_key(|&b| (around(b), -b))?) / 1000.0;
    let mut near: Vec<f64> = frames.iter().map(|&t| off(t, peak)).filter(|d| d.abs() <= near()).collect();
    near.sort_by(f64::total_cmp);
    let median = near.get(near.len() / 2).copied()?;
    Some((peak + median).rem_euclid(PERIOD))
}
