//! `UnityEngine.AnimationCurve.Evaluate` for plain (non-weighted) curves; the server's
//! `math::curve` re-exports it. Bit-exact against the truth `curves` oracle (UnityPlayer's segment
//! cache, f32): every climate curve sample and 9000 random two-key curves.

/// Keys `[time, value, inTangent, outTangent]` in time order; clamped outside the keys (the
/// default wrap mode), cubic Hermite between them.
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
    cached(keys, t, 0.0, t)
}

/// [`evaluate`] for a `Loop` pre/post wrap mode (`ClimateParameters.Temperature`): `WrapTime`
/// repeats `t` into the keys; the cache keeps the segment shifted by `t − wrapped`, so the cubic
/// runs on `t − (lhs.time + offset)`, not `wrapped − lhs.time`. `t` on the last key wraps.
pub fn evaluate_loop(keys: &[[f32; 4]], t: f32) -> f32 {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return 0.0;
    };
    if keys.len() == 1 {
        return first[1];
    }
    let (beg, end) = (first[0], last[0]);
    let w = if t >= beg && t < end { t } else { repeat(t - beg, end - beg) + beg };
    cached(keys, w, t - w, t)
}

/// `Repeat(t, length)`: `t − ⌊t/length⌋·length` clamped to `[0, length]`.
fn repeat(t: f32, length: f32) -> f32 {
    (t - (t / length).floor() * length).clamp(0.0, length)
}

/// The cubic of the segment holding `w`, cached at `lhs.time + offset`, at `t`.
fn cached(keys: &[[f32; 4]], w: f32, offset: f32, t: f32) -> f32 {
    let i = keys.iter().rposition(|k| k[0] <= w).unwrap_or(0).min(keys.len().saturating_sub(2));
    let (a, b) = (keys[i], keys[(i + 1).min(keys.len() - 1)]);
    let [c0, c1, c2, c3] = segment(a, b);
    let s = t - (a[0] + offset);
    ((c0 * s + c1) * s + c2) * s + c3
}

/// The cubic's coefficients for `t − lhs.time` (`CalculateCacheData`, UnityPlayer.so 26139947
/// at 0xc13e50): `1/dx` squared, not `1/dx²`; only a +∞ tangent makes the segment constant.
fn segment(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let (m1, m2) = (a[3], b[2]);
    if m1 == f32::INFINITY || m2 == f32::INFINITY {
        return [0.0, 0.0, 0.0, a[1]];
    }
    let dx = b[0] - a[0];
    let dx = if 0.0001 > dx { 0.0001 } else { dx };
    let dy = b[1] - a[1];
    let inv = 1.0 / dx;
    let inv2 = inv * inv;
    let (d1, d2) = (m1 * dx, dx * m2);
    [(d1 + d2 - dy - dy) * inv2 * inv, (dy + dy + dy - d1 - d1 - d2) * inv2, m1, a[1]]
}

#[cfg(test)]
#[path = "curve_tests.rs"]
mod tests;
