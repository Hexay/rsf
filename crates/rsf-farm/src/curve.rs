//! `UnityEngine.AnimationCurve.Evaluate` for plain (non-weighted, clamped) curves; the server's
//! `math::curve` re-exports it.

/// Keys `[time, value, inTangent, outTangent]` in time order; clamped outside the keys (the
/// default wrap mode), cubic Hermite between them. Bit-exact: UnityPlayer's segment cache, f32
/// (disassembled; mortar spread and 328/329 climate probes, the other a different TOD frame).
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

    /// Temperate's climate segment: the `1/dx²` form gives 18.251392.
    #[test]
    fn native_cache_form() {
        let f = f32::from_bits;
        let (m1, m2) = (f(0x4047_2652), f(0xbb74_ff93));
        let k = [[f(0x40e9_560b), f(0x4174_5d4c), m1, m1], [f(0x4164_ef3f), f(0x41b3_e7c8), m2, m2]];
        assert_eq!(evaluate(&k, f(0x4106_c34d)).to_bits(), 0x4192_02d9);
    }
}
