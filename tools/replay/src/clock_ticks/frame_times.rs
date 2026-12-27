//! `frame_tts`: each recorded frame's vanilla `Time.time` (f32 bits). Unity keeps its clock in double
//! (`Time.time` = f32(T_k), `deltaTime` = f32(T_k − T_{k−1})), so a run's f32 start plus an f64 sum of its dts
//! misses vanilla's f32 by an ulp on many frames. A frame takes its own recorded `Time.time`; one without
//! takes the middle of the range the frames before it leave the double clock (each dt rounded, so ± half its
//! ulp), never a later one (docs/net/replay/SESSIONS.md § Frame grid).
//!
//! Own `Time.time`s: ClockTap records' `tt` (nearly every frame), client packets' `tt` and sends' `stt`, but
//! not `Effect` sends (up to ±2 ulp off their frame) nor any at a whole fixed step (FixedUpdate stamps
//! `Time.fixedTime`). One the frames before rule out is a stray and is skipped.

use rsf_net::tap::Record;
use serde_json::Value;

/// 1 / vanilla's `Time.fixedDeltaTime` (0.0625 in every tap's fixed-step stamps).
const FIXED_STEP_HZ: f32 = 16.0;

/// The frame `Time.time`s the capture recorded: client packets' and sends' frames (not `Effect`)
/// and the clock records' `tt`, except any at a whole fixed step (see the module doc).
pub fn seen(recs: &[Record], clocks: &[super::Rec]) -> Vec<f32> {
    let sends = recs.iter().filter(|r| r.ty != "Effect").filter_map(|r| r.send.map(|s| s.time));
    let ticks = clocks.iter().filter_map(|r| r.tt.map(f32::from_bits));
    recs.iter().filter_map(|r| r.frame.map(|f| f.time)).chain(sends).chain(ticks).filter(|v| v.is_finite() && (v * FIXED_STEP_HZ).fract() != 0.0).collect()
}

/// The f64 range that rounds to `v` as an f32 (round to nearest; ties count as in).
fn rounds_to(v: f32) -> (f64, f64) {
    let (below, above) = (f64::from(v.next_down()), f64::from(v.next_up()));
    let v = f64::from(v);
    ((v + below) / 2.0, (v + above) / 2.0)
}

/// Per frame (as `frames`), its `Time.time` bits; empty when the runs don't start at frame 0.
pub fn frame_times(frames: &[u32], runs: &[[u32; 2]], seen: impl IntoIterator<Item = f32>) -> Vec<u32> {
    if runs.first().is_none_or(|r| r[0] != 0) {
        return Vec::new();
    }
    let dt = |k: usize| f64::from(f32::from_bits(frames[k]));
    // s[k]: frame k's offset from its run's first frame; `at`: run start + s, to place each seen time on its frame
    let mut s = vec![0.0; frames.len()];
    let mut own: Vec<Vec<f32>> = vec![Vec::new(); frames.len()];
    let mut first = vec![false; frames.len()];
    let mut at: Vec<(f64, usize)> = Vec::with_capacity(frames.len());
    for (i, &[from, tt]) in runs.iter().enumerate() {
        let (from, tt) = (from as usize, f32::from_bits(tt));
        let end = runs.get(i + 1).map_or(frames.len(), |r| r[0] as usize).min(frames.len());
        let Some(f) = first.get_mut(from) else { continue };
        *f = true;
        own[from].push(tt);
        for k in from..end {
            s[k] = if k > from { s[k - 1] + dt(k) } else { 0.0 };
            at.push((f64::from(tt) + s[k], k));
        }
    }
    at.sort_by(|a, b| a.0.total_cmp(&b.0));
    for v in seen {
        let x = f64::from(v);
        let j = at.partition_point(|a| a.0 < x);
        let Some(&(t, k)) = [j.checked_sub(1), Some(j)].into_iter().flatten().filter_map(|j| at.get(j)).min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs())) else { continue };
        let (lo, hi) = rounds_to(v);
        // gotcha: a frame no record named can lie nearest; frames are ms apart, the drift under an ulp
        if (t - x).abs() <= 2.0 * (hi - lo) && !own[k].contains(&v) {
            own[k].push(v);
        }
    }
    // [lo, hi]: the double clock at frame k
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    let (mut owned, mut straddled, mut strays) = (0, 0, 0);
    let mut out = Vec::with_capacity(frames.len());
    for k in 0..frames.len() {
        // The recorded dt is itself rounded: taken as exact, a run's sum leaves the narrowed range and rules out true stamps.
        let (short, long) = rounds_to(f32::from_bits(frames[k]));
        (lo, hi) = (lo + short, hi + long);
        let meet = |v: f32| {
            let (a, b) = rounds_to(v);
            Some((lo.max(a), hi.min(b))).filter(|r| r.0 <= r.1)
        };
        // a run flushed at 1024 frames goes on from the one before; after a gap its start alone holds
        let start = first[k].then(|| own[k][0]);
        let found = own[k].iter().find_map(|&v| Some((v, meet(v)?))).or_else(|| start.map(|v| (v, rounds_to(v))));
        let v = match found {
            Some((v, range)) => {
                (lo, hi) = range;
                owned += 1;
                v
            }
            None => {
                strays += own[k].len();
                if lo as f32 != hi as f32 {
                    // TODO(exact): no record of this frame, and the frames before leave its f32 open
                    straddled += 1;
                }
                ((lo + hi) / 2.0) as f32
            }
        };
        out.push(v.to_bits());
    }
    tracing::info!("frame times: {} frames, {owned} own, {} from the frames before ({straddled} undecided); {strays} stray stamps", frames.len(), frames.len() - owned);
    out
}

/// [`frame_times`] over pins' `frames` / `frame_runs` values.
pub fn frame_times_pinned(frames: &Value, runs: &Value, seen: impl IntoIterator<Item = f32>) -> Vec<u32> {
    let frames: Vec<u32> = serde_json::from_value(frames.clone()).unwrap_or_default();
    let runs: Vec<[u32; 2]> = serde_json::from_value(runs.clone()).unwrap_or_default();
    frame_times(&frames, &runs, seen)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 50 frames of a double clock from `start`: (dts bits, each frame's f32 `Time.time`).
    fn clock(start: f64) -> (Vec<u32>, Vec<f32>) {
        let dt = 0.003_906_25_f64 * 1.000_3;
        let t: Vec<f64> = (0..50).map(|k| start + dt * f64::from(k)).collect();
        let dts = (0..50).map(|k| if k == 0 { dt as f32 } else { (t[k] - t[k - 1]) as f32 }.to_bits()).collect();
        (dts, t.iter().map(|&x| x as f32).collect())
    }

    #[test]
    fn every_frame_with_its_own_time_takes_it_and_the_rest_follow_the_double_clock() {
        let (dts, tts) = clock(133.364_474);
        let runs = [[0, tts[0].to_bits()]];
        let got = frame_times(&dts, &runs, tts[..20].iter().copied());
        assert_eq!(got, tts.iter().map(|t| t.to_bits()).collect::<Vec<_>>());
    }

    #[test]
    fn a_frame_never_reads_a_later_frames_time() {
        let (dts, tts) = clock(987.077_270_5);
        let runs = [[0, tts[0].to_bits()]];
        let all = frame_times(&dts, &runs, tts.iter().copied());
        let early = frame_times(&dts, &runs, tts[..10].iter().copied());
        assert_eq!(all[..10], early[..10]);
    }

    #[test]
    fn a_long_runs_rounded_dts_rule_out_no_true_stamp() {
        // uneven frames of 3 to 20 ms, so the dts' roundings don't repeat
        let mut t = vec![49.048_867_3_f64];
        for k in 1..4000u32 {
            t.push(t[t.len() - 1] + 0.003 + f64::from(k * 7919 % 1009) * 1.7e-5);
        }
        let dts: Vec<u32> = (0..t.len()).map(|k| if k == 0 { 0.009 } else { (t[k] - t[k - 1]) as f32 }.to_bits()).collect();
        let tts: Vec<f32> = t.iter().map(|&x| x as f32).collect();
        let runs: Vec<[u32; 2]> = (0..t.len()).step_by(1024).map(|k| [k as u32, tts[k].to_bits()]).collect();
        let got = frame_times(&dts, &runs, tts.iter().copied());
        assert_eq!(got, tts.iter().map(|t| t.to_bits()).collect::<Vec<_>>());
    }

    #[test]
    fn a_run_after_a_gap_starts_at_its_own_time() {
        let (dts, tts) = clock(133.364_474);
        let late: Vec<f32> = tts[25..].iter().map(|t| t + 5.0).collect();
        let runs = [[0, tts[0].to_bits()], [25, late[0].to_bits()]];
        let got = frame_times(&dts, &runs, late.iter().copied());
        assert_eq!(got[25..], late.iter().map(|t| t.to_bits()).collect::<Vec<_>>()[..]);
    }

    #[test]
    fn a_stray_stamp_is_skipped() {
        let (dts, tts) = clock(133.364_474);
        let runs = [[0, tts[0].to_bits()]];
        let mut seen: Vec<f32> = tts.clone();
        seen[5] = tts[5].next_up().next_up();
        let got = frame_times(&dts, &runs, seen.clone());
        // frames 0-4 leave frame 5's f32 undecided: the midpoint lands within an ulp, never on the stray
        assert_ne!(got[5], seen[5].to_bits());
        assert!(got[5].abs_diff(tts[5].to_bits()) <= 1);
        assert_eq!(got[6..], tts[6..].iter().map(|t| t.to_bits()).collect::<Vec<_>>()[..]);
    }

    #[test]
    fn runs_not_from_frame_zero_give_nothing() {
        assert!(frame_times(&[0x3b80_0000], &[[1, 100.0_f32.to_bits()]], []).is_empty());
    }
}
