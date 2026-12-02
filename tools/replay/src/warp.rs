//! Vanilla's game clock over the capture's wall clock. Vanilla runs its world on `Time.time`,
//! which falls behind the wall clock in every frame longer than `maximumDeltaTime` (a loaded
//! botfarm server loses 0.1–7 s in a 90 s window); ours runs one clock. Warping every capture
//! stamp onto `Time.time` (anchored at the first frame) puts each packet, pin and mark at the game
//! time vanilla handled it, and the window's span on vanilla's clock between its saves.
//!
//! Frames come from ClockTap's records (`tt` = the frame's `Time.time`, `t` = wall when written,
//! never before the frame began). The wall − `Time.time` offset only grows, so a frame's start is
//! bounded by the smallest offset of it and every later frame (suffix minimum). Between frames
//! the map is linear; a capture without the records stays as it is.

use crate::clock_ticks::Rec;

#[derive(Debug, Clone, Default)]
pub struct Warp {
    /// (wall, warped) per frame, both strictly increasing.
    pts: Vec<(f64, f64)>,
    /// warped − `Time.time`.
    anchor: f64,
}

/// Each frame's (`Time.time`, wall − `Time.time` at its start), ascending.
fn frame_offsets(recs: &[Rec]) -> Vec<(f64, f64)> {
    let mut frames: Vec<(f64, f64)> = recs.iter().filter_map(|r| Some((f64::from(f32::from_bits(r.tt?)), r.t))).collect();
    frames.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    frames.dedup_by(|b, a| a.0 == b.0);
    let mut off = f64::INFINITY;
    let mut v: Vec<(f64, f64)> = frames
        .iter()
        .rev()
        .map(|&(tt, t)| {
            off = off.min(t - tt);
            (tt, off)
        })
        .collect();
    v.reverse();
    v
}

/// Vanilla's wall clock over its `Time.time`: [`Time.time`, wall − `Time.time`] wherever the
/// offset changes (rsf_server::persist::epoch_at, `Epoch.Current`).
pub fn wall_offsets(recs: &[Rec]) -> Vec<[f64; 2]> {
    let mut v: Vec<[f64; 2]> = frame_offsets(recs).into_iter().map(|(tt, off)| [tt, off]).collect();
    v.dedup_by(|b, a| a[1] == b[1]);
    v
}

impl Warp {
    pub fn new(recs: &[Rec]) -> Self {
        let mut pts: Vec<(f64, f64)> = frame_offsets(recs).into_iter().map(|(tt, off)| (tt + off, tt)).collect();
        pts.dedup_by(|b, a| b.0 <= a.0);
        let anchor = pts.first().map_or(0.0, |p| p.0 - p.1);
        Self { pts: pts.into_iter().map(|(w, tt)| (w, tt + anchor)).collect(), anchor }
    }

    /// A frame-stamped client packet's frame start: its frame's own `Time.time`, exact where
    /// [`Warp::at`] interpolates the wall clock between recorded frames (off by up to a frame
    /// around long ones); `at(start)` without records.
    pub fn frame_start(&self, f: &rsf_net::tap::Frame) -> f64 {
        if self.pts.is_empty() { self.at(f.start) } else { f64::from(f.time) + self.anchor }
    }

    /// `new` over the clock records next to vanilla's `tap` (the run's default warp): puts the raw tap's
    /// stamps on report.json's window clock.
    pub fn of_capture(tap: &std::path::Path) -> Result<Self, String> {
        Ok(Self::new(&crate::clock_ticks::load(&tap.display().to_string())?))
    }

    /// `new`, logged, when `on` (`--warp false`: the identity).
    pub fn for_capture(recs: &[Rec], on: bool) -> Self {
        let w = if on { Self::new(recs) } else { Self::default() };
        if w.lost() > 0.0 {
            tracing::info!("vanilla's Time.time fell {:.3}s behind the wall clock: capture stamps warped onto it", w.lost());
        }
        w
    }

    /// Wall seconds lost to long frames over the recording.
    pub fn lost(&self) -> f64 {
        match (self.pts.first(), self.pts.last()) {
            (Some(a), Some(b)) => (b.0 - b.1) - (a.0 - a.1),
            _ => 0.0,
        }
    }

    /// `w` (capture unix seconds) on vanilla's game clock.
    pub fn at(&self, w: f64) -> f64 {
        let k = self.pts.partition_point(|p| p.0 <= w);
        match (k.checked_sub(1).and_then(|i| self.pts.get(i)), self.pts.get(k)) {
            (Some(&(w0, g0)), Some(&(w1, g1))) => g0 + (w - w0) * (g1 - g0) / (w1 - w0),
            (Some(&(w0, g0)), None) | (None, Some(&(w0, g0))) => g0 + (w - w0),
            (None, None) => w,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(t: f64, tt: f32) -> Rec {
        Rec { t, tt: Some(tt.to_bits()), clock: "needs".into(), ..Default::default() }
    }

    #[test]
    fn a_long_frame_shrinks_to_its_game_time_and_late_stamps_do_not_move_frames() {
        // Frames at tt 10, 10.1, 10.2 (wall 100, 100.1, 100.6: a 0.5 s frame capped to 0.1),
        // 10.3; late records of a frame (100.15, 100.62) leave its start alone.
        let w = Warp::new(&[rec(100.0, 10.0), rec(100.15, 10.1), rec(100.1, 10.1), rec(100.6, 10.2), rec(100.62, 10.2), rec(100.7, 10.3)]);
        assert!((w.lost() - 0.4).abs() < 1e-5);
        assert!((w.at(100.05) - 100.05).abs() < 1e-5);
        assert!((w.at(100.6) - 100.2).abs() < 1e-5);
        assert!((w.at(100.35) - 100.15).abs() < 1e-5);
        assert!((w.at(101.7) - 101.3).abs() < 1e-5);
        assert!((w.at(99.0) - 99.0).abs() < 1e-5);
        assert_eq!(Warp::new(&[]).at(5.0), 5.0);    }
}
