//! `UnityEngine.AnimationCurve.Evaluate` for plain (non-weighted) curves; the server's
//! `math::curve` re-exports it. Bit-exact against the native oracle (`data/oracle/curve-*`):
//! UnityPlayer.so 26139947 `Evaluate` 0xc138a0, `FindIndexForSampling` 0xc13cd0,
//! `CalculateCacheData` 0xc13e50.
//!
//! Gotcha: the curve object keeps one segment cache, consulted before anything else
//! (`time ≤ t < timeEnd`); a wrapped `t` builds it shifted by `t − wrapped`, so a later wrapped `t`
//! can reuse another call's offset and round differently. [`Cache`] carries it between calls.

/// The curve object's segment cache: a cubic in `t − time`, valid on `[time, end)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cache {
    time: f32,
    end: f32,
    coeffs: [f32; 4],
}

impl Default for Cache {
    fn default() -> Self {
        Self { time: f32::INFINITY, end: f32::NEG_INFINITY, coeffs: [0.0; 4] }
    }
}

impl Cache {
    fn at(&self, t: f32) -> f32 {
        let [c0, c1, c2, c3] = self.coeffs;
        let s = t - self.time;
        ((c0 * s + c1) * s + c2) * s + c3
    }
}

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
    build(keys, t, 0.0).at(t)
}

/// [`evaluate_loop_cached`] on a fresh cache.
pub fn evaluate_loop(keys: &[[f32; 4]], t: f32) -> f32 {
    evaluate_loop_cached(keys, t, &mut Cache::default())
}

/// [`evaluate`] for a `Loop` pre/post wrap mode (`ClimateParameters.Temperature`), through the
/// curve's `cache`. `WrapTime`: before the first key `(d − ⌊d/len⌋·len) + beg` unclamped, from the
/// last key on the same clamped to `[beg, end]`; the cache is built at `t − wrapped`.
pub fn evaluate_loop_cached(keys: &[[f32; 4]], t: f32, cache: &mut Cache) -> f32 {
    if t >= cache.time && t < cache.end {
        return cache.at(t);
    }
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return 0.0;
    };
    if keys.len() == 1 {
        return first[1];
    }
    let (beg, end) = (first[0], last[0]);
    let w = if t >= end {
        repeat(t, beg, end).max(beg).min(end)
    } else if t < beg {
        repeat(t, beg, end)
    } else {
        t
    };
    *cache = build(keys, w, t - w);
    cache.at(t)
}

fn repeat(t: f32, beg: f32, end: f32) -> f32 {
    let (d, len) = (t - beg, end - beg);
    (d - (d / len).floor() * len) + beg
}

/// The segment holding `w` (upper bound: `w` on or past the last key gives the last key twice),
/// cached at `offset`.
fn build(keys: &[[f32; 4]], w: f32, offset: f32) -> Cache {
    let n = keys.partition_point(|k| k[0] <= w);
    let i = n.saturating_sub(1);
    let (a, b) = (keys[i], keys[n.min(keys.len() - 1)]);
    Cache { time: a[0] + offset, end: offset + b[0], coeffs: segment(a, b) }
}

/// The cubic's coefficients for `t − lhs.time` (`CalculateCacheData`): `1/dx` squared, not
/// `1/dx²`; only a +∞ tangent makes the segment constant.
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
