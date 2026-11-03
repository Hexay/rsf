//! `UnityEngine.AnimationCurve.Evaluate` for the non-weighted curves the truth dump holds.

/// Keys `[time, value, inTangent, outTangent]` in time order; clamped outside the keys (the
/// default wrap mode), cubic Hermite between them, a non-finite tangent holds the left value.
/// Bit-exact: native f32, as UnityPlayer's segment cache evaluates (mortar spread probes).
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
    let [c0, c1, c2, c3] = segment(a, b);
    let s = t - a[0];
    (s * (s * (s * c0 + c1) + c2)) + c3
}

/// The cubic's coefficients for `t − lhs.time` (`AnimationCurve`'s `CalculateCacheData`).
fn segment(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let (m1, m2) = (a[3], b[2]);
    if !m1.is_finite() || !m2.is_finite() {
        return [0.0, 0.0, 0.0, a[1]];
    }
    let dx = (b[0] - a[0]).max(0.0001);
    let dy = b[1] - a[1];
    let length = 1.0 / (dx * dx);
    let (d1, d2) = (m1 * dx, m2 * dx);
    [(d1 + d2 - dy - dy) * length / dx, (dy + dy + dy - d1 - d1 - d2) * length, m1, a[1]]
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
