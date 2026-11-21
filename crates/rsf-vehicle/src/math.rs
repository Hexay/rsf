//! `Mathf` / `Vector3` / `Quaternion` on arrays: Unity built-ins go to rsf-unity (the oracle-checked
//! ports); what stays here has no rsf-unity port yet.

pub use rsf_unity::arr::{V3, dot, normalized, rotate};
pub use rsf_unity::mathf::{clamp, clamp01, floor_to_int, pow};
pub use rsf_unity::mathf::{inverse_lerp_exact as inverse_lerp, lerp_exact as lerp, move_towards};

/// `Mathf.RoundToInt` (`Math.Round`: halves to even)
// TODO(exact): no rsf-unity Mathf.RoundToInt port; `as` saturates where Mono's cast gives int.MinValue
pub fn round_to_int(v: f32) -> i32 {
    (v as f64).round_ties_even() as i32
}

/// `(x, y, z, w)`
pub type Quat = [f32; 4];

/// `a + b`
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// `a - b`
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `Vector3.Distance`
// TODO(exact): no rsf-unity Vector3.Distance port; assumed magnitude(a - b)
pub fn distance(a: V3, b: V3) -> f32 {
    rsf_unity::arr::magnitude(sub(a, b))
}
