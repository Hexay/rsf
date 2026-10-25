//! Frame-time statistics over one measurement window.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FrameStats {
    pub frames: usize,
    pub mean_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
    /// Mean of the slowest 1 % of frames (at least one): the stutter number.
    pub low1_ms: f64,
}

impl FrameStats {
    pub fn from_secs(frames: &[f32]) -> Self {
        let mut ms: Vec<f64> = frames.iter().map(|s| f64::from(*s) * 1e3).collect();
        ms.sort_by(f64::total_cmp);
        let n = ms.len();
        if n == 0 {
            return Self::default();
        }
        let q = |p: f64| ms[((n - 1) as f64 * p).round() as usize];
        let worst = (n / 100).max(1);
        Self {
            frames: n,
            mean_ms: ms.iter().sum::<f64>() / n as f64,
            p50_ms: q(0.5),
            p95_ms: q(0.95),
            p99_ms: q(0.99),
            max_ms: ms[n - 1],
            low1_ms: ms[n - worst..].iter().sum::<f64>() / worst as f64,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantiles_and_low1() {
        let frames: Vec<f32> = (1..=200).map(|i| i as f32 / 1000.0).collect();
        let s = FrameStats::from_secs(&frames);
        assert_eq!(s.frames, 200);
        assert!((s.mean_ms - 100.5).abs() < 1e-3);
        assert!((s.p50_ms - 101.0).abs() < 1e-3);
        assert!((s.max_ms - 200.0).abs() < 1e-3);
        assert!((s.low1_ms - 199.5).abs() < 1e-3);
        assert_eq!(FrameStats::from_secs(&[]), FrameStats::default());
    }
}
