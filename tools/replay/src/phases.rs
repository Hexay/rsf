//! The phase of vanilla's per-player updates for one connection (rsf_server::entity::admission,
//! `rsf.pins` `update_phases_by_user`): its queued `Entities` go out every 125 ms at the player's
//! own offset, which `lastPlayerTick` drew with `Random.Range`, so the sends cluster on one phase
//! (immediate updates scatter around it). The phase drifts against the tap clock (~18 ms over
//! 270 s in the M5 capture), so it is read per chunk: `[from, phase]` segments.

use std::collections::BTreeMap;

use rsf_net::{Direction, Packet};

use crate::group::Group;
use crate::plan::{Life, Plan};

/// Vanilla's per-player update period: every second `serverTickInterval` (1/16 s).
const PERIOD: f64 = 0.125;
/// Sends this close together are one frame's.
const FRAME: f64 = 0.004;
/// Half-width of the peak window, ms. TODO(exact): a histogram window with no vanilla source.
const PEAK: i32 = 2;
/// Sends this close to the peak are its frames'. TODO(exact): fitted by hold-out, no vanilla source.
const NEAR: f64 = 0.004;
/// Quantile of those sends taken as the frames' start. TODO(exact): fitted by hold-out.
const EDGE: f64 = 0.1;
/// Fewest send frames to trust a chunk's peak.
const MIN_FRAMES: usize = 8;
/// Seconds per segment.
const CHUNK: f64 = 10.0;

/// `update_phases_by_user` of one replayed life, on the life's clock (FinishLoading = 0).
pub fn by_user_of_life(plan: &Plan, life: &Life) -> BTreeMap<String, Vec<[f64; 2]>> {
    let segs = segments(plan, life.finish_loading, life.end, -life.finish_loading);
    let user = plan.session.userid.to_string();
    (!segs.is_empty()).then_some((user, segs)).into_iter().collect()
}

/// `update_phases_by_user` of a group, on the pins' clock, a user's sessions in order.
pub fn by_user_of_group(g: &Group) -> BTreeMap<String, Vec<[f64; 2]>> {
    let mut out: BTreeMap<String, Vec<[f64; 2]>> = BTreeMap::new();
    for m in &g.members {
        let shift = m.unix(0.0) - g.origin();
        let segs = segments(&m.plan, m.life.finish_loading, m.life.end, shift);
        out.entry(m.plan.session.userid.to_string()).or_default().extend(segs);
    }
    out.retain(|_, s| !s.is_empty());
    for segs in out.values_mut() {
        segs.sort_by(|a, b| a[0].total_cmp(&b[0]));
    }
    out
}

/// Per `CHUNK` of the sends between session seconds `from` and `to`, `[chunk start, phase]` on a
/// clock where session time `t` reads `t + shift`; chunks with too few sends are left out.
fn segments(plan: &Plan, from: f64, to: f64, shift: f64) -> Vec<[f64; 2]> {
    let mut frames: Vec<f64> = Vec::new();
    for p in plan.session.packets.iter().filter(|p| p.t >= from && p.t <= to) {
        let (Direction::ServerToClient, Some(Packet::Entities(_))) = (p.dir, p.packet()) else {
            continue;
        };
        if frames.last().is_none_or(|&l| p.t - l > FRAME) {
            frames.push(p.t);
        }
    }
    let mut out = Vec::new();
    let mut start = from;
    while start < to {
        let chunk: Vec<f64> = frames.iter().filter(|&&t| t >= start && t < start + CHUNK).map(|t| t + shift).collect();
        if let Some(p) = phase(&chunk) {
            out.push([start + shift, p]);
        }
        start += CHUNK;
    }
    out
}

/// The phase (seconds in `[0, PERIOD)`) of the frames that admit the player: the peak of the send
/// times, at the `EDGE` quantile of the sends within `NEAR` of it (a frame's sends trail its
/// start, so the cluster's early edge is the grid); `None` with too few. Held out against
/// `update_frames_by_user` (16 gather entries, research/subs-handover.md § Round 3): 77.9% of
/// admissions on the exact frame vs 70.1% for the median less 2 ms.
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
    let peak = (0..125).max_by_key(|&b| (around(b), -b))?;
    let off = |t: f64| (t.rem_euclid(PERIOD) - f64::from(peak) / 1000.0 + PERIOD / 2.0).rem_euclid(PERIOD) - PERIOD / 2.0;
    let mut near: Vec<f64> = frames.iter().map(|&t| off(t)).filter(|d| d.abs() <= NEAR).collect();
    near.sort_by(f64::total_cmp);
    let edge = near.get((near.len() as f64 * EDGE) as usize).copied()?;
    Some((f64::from(peak) / 1000.0 + edge).rem_euclid(PERIOD))
}
