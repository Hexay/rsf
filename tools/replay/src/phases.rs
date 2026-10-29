//! The phase of vanilla's per-player updates for one connection (rsf_server::entity::admission,
//! `rsf.pins` `update_phases_by_user`): its queued `Entities` go out every 125 ms at the player's
//! own offset, which `lastPlayerTick` drew with `Random.Range` — so the ordered sends cluster on
//! one phase. Immediate updates (an RPC's `SendNetworkUpdateImmediate`) scatter around it.

use std::collections::BTreeMap;

use rsf_net::{Direction, Packet};

use crate::group::Group;
use crate::plan::{Life, Plan};

/// `update_phases_by_user` of one replayed life: its phase on the life's clock (FinishLoading = 0).
pub fn by_user_of_life(plan: &Plan, life: &Life) -> BTreeMap<String, Vec<[f64; 2]>> {
    let phase = update_phase(plan, life.finish_loading, life.end, -life.finish_loading);
    phase.map(|p| (plan.session.userid.to_string(), vec![[f64::MIN, p]])).into_iter().collect()
}

/// `update_phases_by_user` of a group: each member's phase from its cut's start, on the pins'
/// clock, a user's sessions in order.
pub fn by_user_of_group(g: &Group) -> BTreeMap<String, Vec<[f64; 2]>> {
    let mut out: BTreeMap<String, Vec<[f64; 2]>> = BTreeMap::new();
    for m in &g.members {
        let shift = m.unix(0.0) - g.origin();
        let Some(p) = update_phase(&m.plan, m.life.finish_loading, m.life.end, shift) else { continue };
        let from = m.life.finish_loading + shift;
        out.entry(m.plan.session.userid.to_string()).or_default().push([from, p]);
    }
    for segs in out.values_mut() {
        segs.sort_by(|a, b| a[0].total_cmp(&b[0]));
    }
    out
}

/// Vanilla's per-player update period: every second `serverTickInterval` (1/16 s).
const PERIOD: f64 = 0.125;
/// Sends this close together are one frame's.
const FRAME: f64 = 0.004;
/// Half-width of the peak window, ms.
const PEAK: i32 = 2;
/// Fewest send frames to trust a peak.
const MIN_FRAMES: usize = 8;

/// The phase (seconds in `[0, PERIOD)`) of the sends between session seconds `from` and `to`, on
/// a clock where session time `t` reads `t + shift`; `None` with too few ordered sends.
pub fn update_phase(plan: &Plan, from: f64, to: f64, shift: f64) -> Option<f64> {
    let mut frames: Vec<f64> = Vec::new();
    for p in plan.session.packets.iter().filter(|p| p.t >= from && p.t <= to) {
        let (Direction::ServerToClient, Some(Packet::Entities(e))) = (p.dir, &p.packet) else {
            continue;
        };
        if e.num != u32::MAX && frames.last().is_none_or(|&l| p.t - l > FRAME) {
            frames.push(p.t);
        }
    }
    frames.iter_mut().for_each(|t| *t += shift);
    if frames.len() < MIN_FRAMES {
        return None;
    }
    let ms = |t: f64| (t.rem_euclid(PERIOD) * 1000.0) as i32;
    let mut hist = [0usize; 125];
    for &t in &frames {
        hist[ms(t).clamp(0, 124) as usize] += 1;
    }
    let around = |b: i32| (-PEAK..=PEAK).map(|d| hist[(b + d).rem_euclid(125) as usize]).sum::<usize>();
    let peak = (0..125).max_by_key(|&b| (around(b), -b))?;
    let mut near: Vec<f64> = frames
        .iter()
        .map(|&t| (t.rem_euclid(PERIOD) - f64::from(peak) / 1000.0 + PERIOD / 2.0).rem_euclid(PERIOD) - PERIOD / 2.0)
        .filter(|d| d.abs() <= f64::from(PEAK + 1) / 1000.0)
        .collect();
    near.sort_by(f64::total_cmp);
    let median = near.get(near.len() / 2).copied()?;
    Some((f64::from(peak) / 1000.0 + median).rem_euclid(PERIOD))
}
