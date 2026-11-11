//! `UnityEngine.Mathf` scalar helpers, f32 throughout as Mono evaluates them.

/// port: Mathf.Clamp01
#[crate::probe::hit]
pub fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

/// port: Mathf.FloorToInt — `(int)Math.Floor(f)`: x64 Mono gives `int.MinValue` for NaN and
/// anything out of `int` range (Rust's `as` saturates instead).
#[crate::probe::hit]
pub fn floor_to_int(f: f32) -> i32 {
    let d = f64::from(f).floor();
    if d >= f64::from(i32::MIN) && d <= f64::from(i32::MAX) { d as i32 } else { i32::MIN }
}

/// port: Mathf.Lerp — `t` clamped.
#[crate::probe::hit]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * clamp01(t)
}

/// port: Mathf.InverseLerp — 0 when `a == b`.
#[crate::probe::hit]
pub fn inverse_lerp(a: f32, b: f32, v: f32) -> f32 {
    if a != b { clamp01((v - a) / (b - a)) } else { 0.0 }
}

/// port: Mathf.MoveTowards
#[crate::probe::hit]
pub fn move_towards(current: f32, target: f32, max_delta: f32) -> f32 {
    if (target - current).abs() <= max_delta {
        return target;
    }
    current + sign(target - current) * max_delta
}

/// port: Mathf.Sign — 1 for zero.
#[crate::probe::hit]
pub fn sign(v: f32) -> f32 {
    if v >= 0.0 { 1.0 } else { -1.0 }
}

// The ports below are bit-exact against build 26139947 (math/unity_tests.rs): Mono evaluates float
// expressions wide (f64) and narrows at each local, argument and field store.

/// port: Mathf.Epsilon — `FloatMinDenormal` (the server does not flush denormals).
pub const EPSILON: f32 = f32::from_bits(1);

/// port: Mathf.Clamp — NaN passes through.
#[crate::probe::hit]
pub fn clamp(v: f32, min: f32, max: f32) -> f32 {
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

/// port: Mathf.Lerp (bit-exact; `lerp` above narrows each step)
#[crate::probe::hit]
pub fn lerp_exact(a: f32, b: f32, t: f32) -> f32 {
    (a as f64 + (b as f64 - a as f64) * clamp01(t) as f64) as f32
}

/// port: Mathf.InverseLerp (bit-exact)
#[crate::probe::hit]
pub fn inverse_lerp_exact(a: f32, b: f32, v: f32) -> f32 {
    if a != b { clamp01(((v as f64 - a as f64) / (b as f64 - a as f64)) as f32) } else { 0.0 }
}

/// port: Mathf.Repeat
#[crate::probe::hit]
pub fn repeat(t: f32, length: f32) -> f32 {
    let floor = ((t as f64 / length as f64) as f32).floor();
    clamp((t as f64 - floor as f64 * length as f64) as f32, 0.0, length)
}

/// port: Mathf.DeltaAngle
#[crate::probe::hit]
pub fn delta_angle(current: f32, target: f32) -> f32 {
    let d = repeat(target - current, 360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

/// port: Mathf.LerpAngle
#[crate::probe::hit]
pub fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let d = delta_angle(a, b);
    (a as f64 + d as f64 * clamp01(t) as f64) as f32
}

/// port: Mathf.Approximately
#[crate::probe::hit]
pub fn approximately(a: f32, b: f32) -> bool {
    let tolerance = (1e-6f32 as f64 * max(a.abs(), b.abs()) as f64) as f32;
    (b - a).abs() < max(tolerance, EPSILON * 8.0)
}

/// port: Mathf.Max — `a > b ? a : b` (unlike `f32::max` on NaN).
#[crate::probe::hit]
pub fn max(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

/// port: Mathf.Min
#[crate::probe::hit]
pub fn min(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

/// port: Mathf.Pow — `Math.Pow` (glibc `pow`, as Mono calls it on Linux) narrowed.
#[crate::probe::hit]
pub fn pow(f: f32, p: f32) -> f32 {
    (f as f64).powf(p as f64) as f32
}
