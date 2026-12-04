//! `frame_run_shift`: each `frames` run's first `Time.time` under its f32. The tap records a run's
//! start as vanilla's f32 `Time.time`, which drops up to half an ulp of the double clock it rounds;
//! the run's later frames (start + f64 sum of its dts) then miss vanilla's f32 `Time.time` by that
//! much. Each run takes the shift that rounds every vanilla frame `Time.time` the tap saw in it
//! (client packets' `tt`, sends' `stt`) to itself: the midpoint of the shifts that do.

use std::collections::BTreeMap;

use serde_json::Value;

/// The f64 range that rounds to `v` as an f32 (round to nearest; ties count as in).
fn rounds_to(v: f32) -> (f64, f64) {
    let (below, above) = (f64::from(v.next_down()), f64::from(v.next_up()));
    let v = f64::from(v);
    ((v + below) / 2.0, (v + above) / 2.0)
}

/// Per run (as `runs`), the shift for its start; 0 for a run no seen `Time.time` falls in or one
/// no shift fits (both logged).
pub fn fit(frames: &[u32], runs: &[[u32; 2]], seen: impl IntoIterator<Item = f32>) -> Vec<f64> {
    let mut at: Vec<(f64, usize)> = Vec::with_capacity(frames.len());
    for (i, &[first, tt]) in runs.iter().enumerate() {
        let end = runs.get(i + 1).map_or(frames.len(), |r| r[0] as usize).min(frames.len());
        let mut t = f64::from(f32::from_bits(tt));
        for (k, &dt) in frames.iter().enumerate().take(end).skip(first as usize) {
            if k > first as usize {
                t += f64::from(f32::from_bits(dt));
            }
            at.push((t, i));
        }
    }
    at.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut bounds: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
    for v in seen.into_iter().filter(|v| v.is_finite()) {
        let (lo, hi) = rounds_to(v);
        let k = at.partition_point(|a| a.0 < f64::from(v));
        let Some(&(t, run)) = [k.checked_sub(1), Some(k)].into_iter().flatten().filter_map(|j| at.get(j)).min_by(|a, b| (a.0 - f64::from(v)).abs().total_cmp(&(b.0 - f64::from(v)).abs())) else { continue };
        // gotcha: a frame no packet named can lie nearest; frames are ms apart, the drift under an ulp
        if (t - f64::from(v)).abs() > 2.0 * (hi - lo) {
            continue;
        }
        let b = bounds.entry(run).or_insert((f64::NEG_INFINITY, f64::INFINITY));
        *b = (b.0.max(lo - t), b.1.min(hi - t));
    }
    let mut empty = Vec::new();
    let mut unseen = Vec::new();
    let shifts = (0..runs.len())
        .map(|i| match bounds.get(&i) {
            Some(&(lo, hi)) if lo <= hi => (lo + hi) / 2.0,
            Some(_) => {
                empty.push(i);
                0.0
            }
            None => {
                unseen.push(i);
                0.0
            }
        })
        .collect();
    if !empty.is_empty() || !unseen.is_empty() {
        tracing::info!("frame runs: {} of {} unshifted (no shift fits: {empty:?}; no tt seen: {unseen:?})", empty.len() + unseen.len(), runs.len());
    }
    shifts
}

/// [`fit`] over pins' `frames` / `frame_runs` values.
pub fn fit_pinned(frames: &Value, runs: &Value, seen: impl IntoIterator<Item = f32>) -> Vec<f64> {
    let frames: Vec<u32> = serde_json::from_value(frames.clone()).unwrap_or_default();
    let runs: Vec<[u32; 2]> = serde_json::from_value(runs.clone()).unwrap_or_default();
    fit(&frames, &runs, seen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_shifts_under_its_f32_start_so_its_frames_round_to_vanillas() {
        let dt = 0.003_906_25_f32 * 1.000_3;
        let true_start = 133.364_474_f64;
        let frames: Vec<u32> = (0..50).map(|_| dt.to_bits()).collect();
        let runs = [[0, (true_start as f32).to_bits()]];
        let seen: Vec<f32> = (0..50).map(|k| (true_start + f64::from(dt) * f64::from(k)) as f32).collect();
        let s = fit(&frames, &runs, seen.iter().copied());
        let mut t = f64::from(true_start as f32) + s[0];
        for (k, &v) in seen.iter().enumerate() {
            if k > 0 {
                t += f64::from(dt);
            }
            assert_eq!(t as f32, v, "frame {k}");
        }
    }

    #[test]
    fn a_zero_seen_time_fits_like_any_other() {
        assert_eq!(fit(&[0x3b80_0000], &[[0, 0.0_f32.to_bits()]], [0.0]), vec![0.0]);
    }

    #[test]
    fn a_run_without_a_seen_time_keeps_its_start() {
        assert_eq!(fit(&[0x3b80_0000], &[[0, 100.0_f32.to_bits()]], []), vec![0.0]);
    }
}
