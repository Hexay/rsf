//! `TOD_Time.timeCurve` / `timeCurveInverse` (see `tod`).

use crate::math::curve::{Cache, evaluate_loop_cached};

/// `TOD_Time.timeCurve` / `timeCurveInverse`: keys `[time, value, in, out]`, looping.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeCurves {
    curve: Vec<[f32; 4]>,
    inverse: Vec<[f32; 4]>,
    /// The two curve objects' segment caches (`rsf_farm::curve` § Gotcha); not saved.
    caches: [Cache; 2],
}

impl TimeCurves {
    /// port: TOD_Time.ApproximateCurve — `TimeCurve` sampled at hours 0..=24, kept rising.
    #[crate::probe::hit]
    pub fn new(samples: &[f32; 25]) -> Self {
        let mut num = -0.01f32;
        let vals: Vec<f32> = samples
            .iter()
            .map(|&s| {
                num = (num + 0.01).max(s);
                num
            })
            .collect();
        let hours = (0..25).map(|i| i as f32);
        Self {
            curve: linear_tangents(hours.clone().zip(vals.iter().copied())),
            inverse: linear_tangents(vals.iter().copied().zip(hours)),
            caches: [Cache::default(); 2],
        }
    }

    /// `timeCurve.Evaluate(x)` (Loop).
    pub(super) fn curve(&mut self, x: f32) -> f32 {
        evaluate_loop_cached(&self.curve, x, &mut self.caches[0])
    }

    /// `timeCurveInverse.Evaluate(x)` (Loop).
    pub(super) fn inverse(&mut self, x: f32) -> f32 {
        evaluate_loop_cached(&self.inverse, x, &mut self.caches[1])
    }
}

/// port: TOD_Time.CalculateLinearTangents
#[crate::probe::hit]
fn linear_tangents(pts: impl Iterator<Item = (f32, f32)>) -> Vec<[f32; 4]> {
    let mut k: Vec<[f32; 4]> = pts.map(|(t, v)| [t, v, 0.0, 0.0]).collect();
    for i in 0..k.len() {
        if i > 0 {
            k[i][2] = (k[i][1] - k[i - 1][1]) / (k[i][0] - k[i - 1][0]);
        }
        if i + 1 < k.len() {
            k[i][3] = (k[i + 1][1] - k[i][1]) / (k[i + 1][0] - k[i][0]);
        }
    }
    k
}
