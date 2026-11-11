//! `UnityEngine.AnimationCurve.Evaluate` for plain (non-weighted, clamped) curves: a copy of
//! rsf-server's `math::curve` (the checked reference) so this crate stays server-free.

/// Keys `[time, value, inTangent, outTangent]` in time order.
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
