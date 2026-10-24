//! Per-channel statistics of one pass target pair over the compared pixels.

use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize)]
pub struct ChannelStats {
    pub mean_ref: f64,
    pub mean_ours: f64,
    /// mean(ours - ref).
    pub bias: f64,
    pub mean_abs: f64,
    pub p95_abs: f64,
    pub rmse: f64,
    /// mean_ours / mean_ref.
    pub ratio: f64,
    /// Pearson correlation (structure regardless of gain/offset).
    pub corr: f64,
}

fn p95(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let k = (v.len() * 95 / 100).min(v.len() - 1);
    *v.select_nth_unstable_by(k, f64::total_cmp).1
}

/// Stats over the pixels where `mask` is set and both values are finite.
pub fn channel(a: &[f32], b: &[f32], mask: &[bool]) -> ChannelStats {
    let pairs: Vec<(f64, f64)> = a
        .iter()
        .zip(b)
        .zip(mask)
        .filter(|((x, y), m)| **m && x.is_finite() && y.is_finite())
        .map(|((x, y), _)| (f64::from(*x), f64::from(*y)))
        .collect();
    let n = pairs.len().max(1) as f64;
    let mean_ref = pairs.iter().map(|p| p.0).sum::<f64>() / n;
    let mean_ours = pairs.iter().map(|p| p.1).sum::<f64>() / n;
    let (mut sab, mut saa, mut sbb) = (0.0, 0.0, 0.0);
    for (x, y) in &pairs {
        let (dx, dy) = (x - mean_ref, y - mean_ours);
        sab += dx * dy;
        saa += dx * dx;
        sbb += dy * dy;
    }
    let abs: Vec<f64> = pairs.iter().map(|(x, y)| (y - x).abs()).collect();
    ChannelStats {
        mean_ref,
        mean_ours,
        bias: mean_ours - mean_ref,
        mean_abs: abs.iter().sum::<f64>() / n,
        rmse: (pairs.iter().map(|(x, y)| (y - x).powi(2)).sum::<f64>() / n).sqrt(),
        p95_abs: p95(abs),
        ratio: if mean_ref.abs() > 1e-12 {
            mean_ours / mean_ref
        } else {
            0.0
        },
        corr: if saa > 0.0 && sbb > 0.0 {
            sab / (saa * sbb).sqrt()
        } else {
            0.0
        },
    }
}

/// Mean and p95 angle (degrees) between unit normals given as x/y/z channel triples.
pub fn normal_angle(a: &[Vec<f32>], b: &[Vec<f32>], mask: &[bool]) -> (f64, f64) {
    let ang: Vec<f64> = (0..mask.len())
        .filter(|&i| mask[i])
        .map(|i| {
            let d: f32 = (0..3).map(|c| a[c][i] * b[c][i]).sum();
            f64::from(d.clamp(-1.0, 1.0).acos().to_degrees())
        })
        .collect();
    let mean = ang.iter().sum::<f64>() / ang.len().max(1) as f64;
    (mean, p95(ang))
}

/// Mean and p95 of |ours - ref| / ref for eye depths.
pub fn depth_relative(a: &[f32], b: &[f32], mask: &[bool]) -> (f64, f64) {
    let rel: Vec<f64> = (0..mask.len())
        .filter(|&i| mask[i] && a[i].is_finite() && b[i].is_finite() && a[i] > 0.0)
        .map(|i| f64::from((b[i] - a[i]).abs() / a[i]))
        .collect();
    let mean = rel.iter().sum::<f64>() / rel.len().max(1) as f64;
    (mean, p95(rel))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_shows_in_ratio_not_corr() {
        let a = [0.1f32, 0.2, 0.3, 0.4];
        let b = a.map(|v| v * 2.0);
        let s = channel(&a, &b, &[true; 4]);
        assert!((s.ratio - 2.0).abs() < 1e-6 && (s.corr - 1.0).abs() < 1e-6);
        assert!((s.bias - 0.25).abs() < 1e-6);
    }
}
