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
    let peak = (0..125).max_by_key(|&b| (around(b), -b))?;
    let off = |t: f64| (t.rem_euclid(PERIOD) - f64::from(peak) / 1000.0 + PERIOD / 2.0).rem_euclid(PERIOD) - PERIOD / 2.0;
    let mut near: Vec<f64> = frames.iter().map(|&t| off(t)).filter(|d| d.abs() <= f64::from(PEAK + 1) / 1000.0).collect();
    near.sort_by(f64::total_cmp);
    let median = near.get(near.len() / 2).copied()?;
    Some((f64::from(peak) / 1000.0 + median).rem_euclid(PERIOD))
}
