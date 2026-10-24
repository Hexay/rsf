//! `UnityEngine.AnimationCurve.Evaluate` for the non-weighted curves the truth dump holds.

/// Keys `[time, value, inTangent, outTangent]` in time order; clamped outside the keys (the
/// default wrap mode), cubic Hermite between them, a non-finite tangent holds the left value.
pub fn evaluate(keys: &[[f32; 4]], t: f32) -> f32 {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return 0.0;
    };
    if t <= first[0] {
        return first[1];
    }
    if t >= last[0] {
        return last[1];
    }
    let i = keys.iter().rposition(|k| k[0] <= t).unwrap_or(0);
    let (a, b) = (keys[i], keys[(i + 1).min(keys.len() - 1)]);
    let dt = b[0] - a[0];
    if dt <= 0.0 || !a[3].is_finite() || !b[2].is_finite() {
        return a[1];
    }
    let s = (t - a[0]) / dt;
    let (s2, s3) = (s * s, s * s * s);
    let (m0, m1) = (a[3] * dt, b[2] * dt);
    (2.0 * s3 - 3.0 * s2 + 1.0) * a[1]
        + (s3 - 2.0 * s2 + s) * m0
        + (-2.0 * s3 + 3.0 * s2) * b[1]
        + (s3 - s2) * m1
}

#[cfg(test)]
mod tests {
    use super::evaluate;

    #[test]
    fn hermite_hits_its_keys_and_clamps() {
        let k = [[0.0, 1.0, 0.0, 0.0], [1.0, 2.0, 0.0, 0.0]];
        assert_eq!(evaluate(&k, -1.0), 1.0);
        assert_eq!(evaluate(&k, 0.0), 1.0);
        assert_eq!(evaluate(&k, 2.0), 2.0);
        assert!((evaluate(&k, 0.5) - 1.5).abs() < 1e-6);
    }
}
