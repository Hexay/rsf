//! The phase of vanilla's per-player updates for one connection (rsf_server::entity::admission,
//! `rsf.pins` `update_phases_by_user`): its queued `Entities` go out every 125 ms at the player's
//! own offset, which `lastPlayerTick` drew with `Random.Range`, so the sends cluster on one phase
//! (immediate updates scatter around it). The phase drifts against the tap clock (~18 ms over
//! 270 s in the M5 capture), so it is read per chunk: `[from, phase]` segments.
//! `update_send_frames_by_user`: in captures whose sends carry their frame (`sf`/`stt`), the
//! `Time.time` (bits) of each frame whose sends sit on that phase: the frames vanilla's updates flushed
//! in, by identity (`entity::admission` treats them as `update_frames_by_user`).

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

type ByUser<T> = BTreeMap<String, Vec<T>>;

/// `update_phases_by_user` and `update_send_frames_by_user` of one replayed life, the phases on
/// the life's clock (FinishLoading = 0).
pub fn by_user_of_life(plan: &Plan, life: &Life) -> (ByUser<[f64; 2]>, ByUser<u32>) {
    let (segs, frames) = segments(plan, life.finish_loading, life.end, -life.finish_loading);
    let user = plan.session.userid.to_string();
    let phases = (!segs.is_empty()).then(|| (user.clone(), segs)).into_iter().collect();
    (phases, frames.filter(|f| !f.is_empty()).map(|f| (user, f.into_iter().map(f32::to_bits).collect())).into_iter().collect())
}

/// `update_phases_by_user` and `update_send_frames_by_user` of a group, the phases on the pins'
/// clock, a user's sessions in order. A user gets send frames only when every session has them.
pub fn by_user_of_group(g: &Group) -> (ByUser<[f64; 2]>, ByUser<u32>) {
    let mut phases: ByUser<[f64; 2]> = BTreeMap::new();
    let mut frames: BTreeMap<String, Option<Vec<f32>>> = BTreeMap::new();
    for m in &g.members {
        let shift = m.unix(0.0) - g.origin();
        let (segs, fr) = segments(&m.plan, m.life.finish_loading, m.life.end, shift);
        let user = m.plan.session.userid.to_string();
        phases.entry(user.clone()).or_default().extend(segs);
        let all = frames.entry(user).or_insert_with(|| Some(Vec::new()));
        *all = all.take().zip(fr).map(|(mut a, f)| {
            a.extend(f);
            a
        });
    }
    phases.retain(|_, s| !s.is_empty());
    for segs in phases.values_mut() {
        segs.sort_by(|a, b| a[0].total_cmp(&b[0]));
    }
    let frames = frames.into_iter().filter_map(|(u, f)| f.filter(|f| !f.is_empty()).map(|mut f| {
        f.sort_by(f32::total_cmp);
        (u, f.into_iter().map(f32::to_bits).collect())
    }));
    (phases, frames.collect())
}

/// Per `CHUNK` of the sends between session seconds `from` and `to`, `[chunk start, phase]` on a
/// clock where session time `t` reads `t + shift` (chunks with too few sends are left out), and
/// the `Time.time` of the send frames on each chunk's phase; `None` when a send lacks its frame.
fn segments(plan: &Plan, from: f64, to: f64, shift: f64) -> (Vec<[f64; 2]>, Option<Vec<f32>>) {
    let mut frames: Vec<f64> = Vec::new();
    let mut sent: Option<Vec<(f64, f32)>> = Some(Vec::new());
    for p in plan.session.packets.iter().filter(|p| p.t >= from && p.t <= to) {
        let (Direction::ServerToClient, Some(Packet::Entities(_))) = (p.dir, &p.packet) else {
            continue;
        };
        if frames.last().is_none_or(|&l| p.t - l > FRAME) {
            frames.push(p.t);
        }
        sent = sent.zip(p.send_time).map(|(mut s, stt)| {
            if s.last().is_none_or(|l| l.1.to_bits() != stt.to_bits()) {
                s.push((p.t, stt));
            }
            s
        });
    }
    let mut out = Vec::new();
    let mut on: Vec<f32> = Vec::new();
    let mut start = from;
    while start < to {
        let chunk: Vec<f64> = frames.iter().filter(|&&t| t >= start && t < start + CHUNK).map(|t| t + shift).collect();
        if let Some(p) = phase(&chunk) {
            out.push([start + shift, p]);
            let in_chunk = sent.iter().flatten().filter(|s| s.0 >= start && s.0 < start + CHUNK);
            on.extend(in_chunk.filter(|s| off(s.0 + shift, p).abs() <= near()).map(|s| s.1));
        }
        start += CHUNK;
    }
    (out, sent.map(|_| on))
}

/// `t`'s offset from phase `p`, seconds in `[-PERIOD/2, PERIOD/2)`.
fn off(t: f64, p: f64) -> f64 {
    (t.rem_euclid(PERIOD) - p + PERIOD / 2.0).rem_euclid(PERIOD) - PERIOD / 2.0
}

/// How far from the peak a send is still on it, seconds (the peak window's own width).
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
