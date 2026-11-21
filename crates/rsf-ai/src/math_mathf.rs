//! `Mathf` scalars the livestock ports use, mirrored body-for-body from rsf-server
//! `math::mathf` (the oracle-checked ports); this crate can't call them, so each carries the
//! Env-routing TODO.

/// `Mathf.Max`: `a > b ? a : b`.
fn max(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

// TODO(exact): Env → rsf_server::math::mathf::move_towards (mirrored)
pub fn move_towards(current: f32, target: f32, max_delta: f32) -> f32 {
    if (target - current).abs() <= max_delta {
        return target;
    }
    let sign = if target - current >= 0.0 { 1.0 } else { -1.0 };
    current + sign * max_delta
}

// TODO(exact): Env → rsf_server::math::mathf::approximately (mirrored)
pub fn approximately(a: f32, b: f32) -> bool {
    let tolerance = (1e-6f32 as f64 * max(a.abs(), b.abs()) as f64) as f32;
    (b - a).abs() < max(tolerance, f32::from_bits(1) * 8.0)
}

// TODO(exact): Env → rsf_server::math::mathf (no RoundToInt port there yet; Math.Round is half-to-even)
pub fn round_to_int(x: f32) -> i32 {
    let d = f64::from(x).round_ties_even();
    if d >= f64::from(i32::MIN) && d <= f64::from(i32::MAX) { d as i32 } else { i32::MIN }
}

// TODO(exact): Env → rsf_server::math::mathf::floor_to_int (mirrored: int.MinValue for NaN/out of range)
pub fn floor_to_int(f: f32) -> i32 {
    let d = f64::from(f).floor();
    if d >= f64::from(i32::MIN) && d <= f64::from(i32::MAX) { d as i32 } else { i32::MIN }
}
