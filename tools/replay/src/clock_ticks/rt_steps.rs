//! Vanilla's `realtimeSinceStartup` against `Time.time` over the window, as the steps of its skew:
//! per frame from `frames` `rt`/`drts` when recorded, else from EnvSync's `engineTime` pairs with
//! each change on the frames capped at `maximumDeltaTime` between them (only those run longer on
//! the wall clock). Pins `clock_ticks.rt_steps` (rsf_server::sim::real_time).
//! Frameless taps keep the save's skew: without frames a stall can't be placed between two pairs
//! 5 s apart (combat4's +0.18 s at 1991.48 landed inside a respawn wait vanilla measured under 5 s).

use super::Rec;

/// `Time.maximumDeltaTime` (0.125) as f32 bits.
const MAX_DT: u32 = 0x3E00_0000;
/// Skew moves below this are where in the frame realtime was read, not a stall.
const JITTER: f32 = 5e-4;

/// (`Time.time` bits, realtime − `Time.time` from then on), in time order, after the start save's
/// `Time.time` `save` (its frame keeps the save's own skew, which the disk clocks advance from).
pub fn rt_steps(recs: &[Rec], pairs: &[(u32, u32)], save: Option<f64>) -> Vec<(u32, f32)> {
    let frames = frames(recs);
    if frames.is_empty() {
        return Vec::new();
    }
    let points: Vec<(f32, f32)> = if frames.iter().any(|f| f.rt.is_some()) {
        frames.iter().filter_map(|f| Some((f.tt, f.rt? - f.tt))).collect()
    } else {
        from_pairs(&frames, pairs)
    };
    let mut out: Vec<(u32, f32)> = Vec::new();
    for (tt, skew) in points.into_iter().filter(|&(tt, _)| save.is_none_or(|s| f64::from(tt) > s)) {
        if out.last().is_none_or(|&(_, s)| (skew - s).abs() > JITTER) {
            out.push((tt.to_bits(), skew));
        }
    }
    out
}

struct Frame {
    tt: f32,
    capped: bool,
    rt: Option<f32>,
}

/// The slice's frames (`frames` records; each `dts` entry is its frame's `deltaTime`).
fn frames(recs: &[Rec]) -> Vec<Frame> {
    let mut out = Vec::new();
    for r in recs.iter().filter(|r| r.clock == "frames") {
        let Some(tt) = r.tt else { continue };
        let mut rt = r.rt.filter(|_| r.drts.len() + 1 == r.dts.len());
        let mut t = f32::from_bits(tt);
        for (i, &d) in r.dts.iter().enumerate() {
            if i > 0 {
                t += f32::from_bits(d);
                rt = rt.map(|v| v.wrapping_add(r.drts[i - 1]));
            }
            out.push(Frame { tt: t, capped: d == MAX_DT, rt: rt.map(f32::from_bits) });
        }
    }
    out
}

/// Pair to pair, each skew change spread over the capped frames between (none: at the pair).
fn from_pairs(frames: &[Frame], pairs: &[(u32, u32)]) -> Vec<(f32, f32)> {
    let mut ps: Vec<(f32, f32)> = pairs.iter().map(|&(t, e)| (f32::from_bits(t), f32::from_bits(e) - f32::from_bits(t))).collect();
    ps.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Gotcha: engineTime is read mid-frame, so a pair's skew is the frame's plus noise (deaths4: ±6 ms,
    // a 5 s respawn wait read 4.9997 s); the frame's only grows, so it is the minimum from then on.
    let mut low = f32::INFINITY;
    for p in ps.iter_mut().rev() {
        low = low.min(p.1);
        p.1 = low;
    }
    let mut out = Vec::new();
    let mut prev: Option<(f32, f32)> = None;
    for (t, skew) in ps {
        if let Some((t0, s0)) = prev {
            let capped: Vec<f32> = frames.iter().filter(|f| f.capped && f.tt > t0 && f.tt <= t).map(|f| f.tt).collect();
            let n = capped.len() as f32;
            for (i, c) in capped.into_iter().enumerate() {
                out.push((c, s0 + (skew - s0) * (i as f32 + 1.0) / n));
            }
        }
        out.push((t, skew));
        prev = Some((t, skew));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames_rec(tt: f32, dts: &[f32], rt: Option<f32>, drts: &[u32]) -> Rec {
        Rec { clock: "frames".into(), tt: Some(tt.to_bits()), dts: dts.iter().map(|d| d.to_bits()).collect(), rt: rt.map(f32::to_bits), drts: drts.to_vec(), ..Default::default() }
    }

    #[test]
    fn a_pair_to_pair_change_lands_on_the_capped_frames_between() {
        let recs = [frames_rec(10.0, &[0.01, 0.125, 0.01, 0.125], None, &[])];
        let pairs = [(9.0f32.to_bits(), 70.0f32.to_bits()), (11.0f32.to_bits(), 72.2f32.to_bits())];
        let steps = rt_steps(&recs, &pairs, None);
        assert_eq!(steps.len(), 3, "{steps:?}");
        assert_eq!(steps[0], (9.0f32.to_bits(), 61.0));
        assert!((steps[1].1 - 61.1).abs() < 1e-3 && (steps[2].1 - 61.2).abs() < 1e-3, "{steps:?}");
    }

    #[test]
    fn a_pairs_read_noise_above_a_later_pair_is_dropped() {
        let pairs = [(9.0f32, 70.006f32), (10.0, 71.0), (11.0, 72.003), (12.0, 73.0)].map(|(t, e)| (t.to_bits(), e.to_bits()));
        let steps = rt_steps(&[frames_rec(9.5, &[0.01, 0.01], None, &[])], &pairs, None);
        assert_eq!(steps.len(), 1, "{steps:?}");
        assert!((steps[0].1 - 61.0).abs() < 1e-4, "{steps:?}");
        assert_eq!(rt_steps(&[], &pairs, None), vec![], "no frames: the save's skew throughout");
    }

    #[test]
    fn recorded_frame_realtime_wins_after_the_start_save() {
        // realtime as bits steps by the drts' bit deltas: 100.0 then 100.25 (+0.125 stall)
        let (a, b) = (100.0f32.to_bits(), 100.25f32.to_bits());
        let recs = [frames_rec(10.0, &[0.01, 0.125], Some(100.0), &[b - a])];
        assert_eq!(rt_steps(&recs, &[], None), vec![(10.0f32.to_bits(), 90.0), ((10.0f32 + 0.125).to_bits(), 100.25 - 10.125)]);
        assert_eq!(rt_steps(&recs, &[], Some(10.0)), vec![((10.0f32 + 0.125).to_bits(), 100.25 - 10.125)]);
    }
}
