//! Mathf as Mono runs it: float expressions evaluate wide (f64) and narrow at each local, argument,
//! return and field store (rsf-server `math::mathf`'s `_exact` ports, the checked reference). A
//! single f32 op is the same either way; multi-op expressions here go through f64 by hand.

pub fn w(x: f32) -> f64 {
    f64::from(x)
}

pub fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

/// port: Mathf.Lerp
#[rsf_port::track]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    (w(a) + (w(b) - w(a)) * w(clamp01(t))) as f32
}

/// port: Mathf.InverseLerp
#[rsf_port::track]
pub fn inverse_lerp(a: f32, b: f32, v: f32) -> f32 {
    if a != b { clamp01(((w(v) - w(a)) / (w(b) - w(a))) as f32) } else { 0.0 }
}

/// port: Mathf.RoundToInt — `(int)Math.Round(f)`: half to even.
#[rsf_port::track]
pub fn round_to_int(f: f32) -> i32 {
    cvt(f64::from(f).round_ties_even())
}

/// port: Mathf.CeilToInt
#[rsf_port::track]
pub fn ceil_to_int(f: f32) -> i32 {
    cvt(f64::from(f).ceil())
}

/// Mono's `(int)double` (x86 cvttsd2si): NaN and out-of-range give int.MinValue, not a saturated value.
fn cvt(d: f64) -> i32 {
    if (-2_147_483_648.0..2_147_483_648.0).contains(&d) { d as i32 } else { i32::MIN }
}

/// port: Mathf.Min / Max (float): `a < b ? a : b` / `a > b ? a : b`.
#[rsf_port::track]
pub fn min(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

pub fn max(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

/// port: GrowableEntity.RemapValue
#[rsf_port::track]
pub fn remap_value(v: f32, min_a: f32, max_a: f32, min_b: f32, max_b: f32) -> f32 {
    if v >= max_a {
        return max_b;
    }
    lerp(min_b, max_b, inverse_lerp(min_a, max_a, v))
}
