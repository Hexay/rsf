//! Which player each of vanilla's probed terrain checks was, when the probe did not say
//! (`terrain_gate`): `ShouldIgnore`, which names the player, hits its probe cap a few hundred ms
//! into most wall seconds; `TestInsideTerrain` (static, a position only) does not.
//!
//! The checks run on frames `frameCount ≡ netId (mod SLICE)`, so two consecutive checks of
//! players a, b lie `(b − a) mod SLICE` frames apart (+ SLICE per cycle a check skipped). A
//! Viterbi pass over the checks, states = the players, picks the labelling whose gaps best fit
//! the local frame time (median of the gaps between adjacent labelled checks within `NEAR`),
//! with the labelled checks fixed, a player only within `PAD` of its first and last labelled
//! check, and a small cost for a position away from the player's labelled ones. Hold-out on the
//! hunt-2/hunt-9 windows (every other label hidden, prototype): 3–6 % of hidden checks mislabelled.
//! An estimate, not vanilla's frames: new captures carry ClockTap's `terrain` records instead.

use std::collections::BTreeMap;

/// `ConVar.AntiHack.terrain_timeslice`'s default.
const SLICE: u64 = 64;
const PAD: f64 = 1.0;
const NEAR: f64 = 2.0;
/// Frames of cost per metre from the player's labelled position (capped at `POS_CAP`).
const POS_COST: f64 = 1.0;
const POS_CAP: f64 = 5.0;
const NOMINAL_FRAME: f64 = 1.0 / 240.0;

pub struct Call {
    /// Unix seconds (warped).
    pub t: f64,
    pub pos: [f32; 3],
    /// The player's net id, when the probe named it.
    pub ply: Option<u64>,
}

/// Frames from a check of `a` to the next of `b`.
fn gap(a: u64, b: u64) -> u64 {
    match (b % SLICE + SLICE - a % SLICE) % SLICE {
        0 if a == b => SLICE,
        n => n,
    }
}

/// The cycles a gap of `dt` seconds skipped past `n` frames, at `d` seconds a frame.
fn cycles(dt: f64, n: u64, d: f64) -> u64 {
    ((dt / d - n as f64) / SLICE as f64).round().max(0.0) as u64
}

fn frame_err(dt: f64, n: u64, d: f64) -> f64 {
    if n == 0 {
        return dt / d;
    }
    let k = cycles(dt, n, d);
    (dt / d - (n + SLICE * k) as f64).abs() + 2.0 * k as f64
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied()
}

/// Seconds a frame around each call.
fn frame_times(calls: &[Call]) -> Vec<f64> {
    let mut pts = Vec::new();
    for w in calls.windows(2) {
        if let (Some(a), Some(b)) = (w[0].ply, w[1].ply) {
            let (n, dt) = (gap(a, b), w[1].t - w[0].t);
            let frames = n + SLICE * cycles(dt, n, NOMINAL_FRAME);
            if n >= 4 {
                pts.push((w[1].t, dt / frames as f64));
            }
        }
    }
    calls
        .iter()
        .map(|c| {
            let lo = pts.partition_point(|p| p.0 < c.t - NEAR);
            let hi = pts.partition_point(|p| p.0 <= c.t + NEAR);
            median(pts[lo..hi].iter().map(|p| p.1).collect()).unwrap_or(NOMINAL_FRAME)
        })
        .collect()
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f64 {
    a.iter().zip(b).map(|(x, y)| f64::from(x - y).powi(2)).sum::<f64>().sqrt()
}

/// Each call's player (`None`: no player was in reach).
pub fn fit(calls: &[Call]) -> Vec<Option<u64>> {
    let mut span: BTreeMap<u64, (f64, f64)> = BTreeMap::new();
    for c in calls {
        if let Some(p) = c.ply {
            let s = span.entry(p).or_insert((c.t, c.t));
            *s = (s.0.min(c.t), s.1.max(c.t));
        }
    }
    let plys: Vec<u64> = span.keys().copied().collect();
    let d = frame_times(calls);
    // Each player's labelled positions around every call: the last before and the next after.
    let mut near: Vec<Vec<Vec<[f32; 3]>>> = vec![vec![Vec::new(); plys.len()]; calls.len()];
    for order in [false, true] {
        let mut last: Vec<Option<[f32; 3]>> = vec![None; plys.len()];
        let idx: Vec<usize> = if order { (0..calls.len()).rev().collect() } else { (0..calls.len()).collect() };
        for i in idx {
            for (j, l) in last.iter().enumerate() {
                near[i][j].extend(*l);
            }
            if let Some(j) = calls[i].ply.and_then(|p| plys.iter().position(|&q| q == p)) {
                last[j] = Some(calls[i].pos);
            }
        }
    }
    let allowed = |i: usize, j: usize| {
        let (c, p) = (&calls[i], plys[j]);
        let (a, b) = span[&p];
        c.ply.map_or(c.t >= a - PAD && c.t <= b + PAD, |q| q == p)
    };
    let emit = |i: usize, j: usize| match calls[i].ply {
        Some(_) => 0.0,
        None => POS_COST * near[i][j].iter().map(|&q| dist(calls[i].pos, q)).fold(POS_CAP, f64::min),
    };
    let mut cost: Vec<Vec<f64>> = Vec::with_capacity(calls.len());
    let mut back: Vec<Vec<Option<usize>>> = Vec::with_capacity(calls.len());
    for i in 0..calls.len() {
        let prev = i.checked_sub(1).and_then(|p| cost.get(p)).filter(|row| row.iter().any(|c| c.is_finite()));
        let (row, from): (Vec<f64>, Vec<Option<usize>>) = (0..plys.len())
            .map(|j| {
                if !allowed(i, j) {
                    return (f64::INFINITY, None);
                }
                let Some(prev) = prev else { return (emit(i, j), None) };
                let dt = calls[i].t - calls[i - 1].t;
                let best = (0..plys.len())
                    .filter(|&k| prev[k].is_finite())
                    .map(|k| (prev[k] + frame_err(dt, gap(plys[k], plys[j]), d[i]), k))
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                best.map_or((f64::INFINITY, None), |(c, k)| (c + emit(i, j), Some(k)))
            })
            .unzip();
        cost.push(row);
        back.push(from);
    }
    let mut out = vec![None; calls.len()];
    let mut cur: Option<usize> = None;
    for i in (0..calls.len()).rev() {
        let row = &cost[i];
        let j = cur.or_else(|| (0..plys.len()).filter(|&j| row[j].is_finite()).min_by(|&a, &b| row[a].total_cmp(&row[b])));
        out[i] = j.map(|j| plys[j]);
        cur = j.and_then(|j| back[i][j]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(t: f64, ply: Option<u64>) -> Call {
        Call { t, pos: [0.0; 3], ply }
    }

    #[test]
    fn unlabelled_checks_follow_the_frame_gaps_between_players() {
        // Players at phases 0, 9, 40 (net ids 64, 9, 104); 5 ms frames.
        let f = 0.005;
        let at = |frame: u64| 100.0 + frame as f64 * f;
        let calls = vec![
            call(at(0), Some(64)),
            call(at(9), Some(9)),
            call(at(40), Some(104)),
            call(at(64), Some(64)),
            call(at(73), None),
            call(at(104), None),
            call(at(128), None),
            call(at(137), Some(9)),
            // 104 skipped this cycle (ShouldIgnore): 64 follows 9 by 55 frames.
            call(at(192), None),
            call(at(201), Some(9)),
            call(at(232), Some(104)),
        ];
        let got = fit(&calls);
        assert_eq!(got, [64, 9, 104, 64, 9, 104, 64, 9, 64, 9, 104].map(Some).to_vec());
    }

    #[test]
    fn gaps_wrap_the_slice() {
        assert_eq!(gap(64, 9), 9);
        assert_eq!(gap(104, 64), 24);
        assert_eq!(gap(9, 9), SLICE);
        assert_eq!(gap(9, 73), 0);
    }
}
