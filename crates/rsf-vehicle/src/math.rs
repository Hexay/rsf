//! `Mathf` / `Vector3` / `Quaternion` on arrays: Unity built-ins come from rsf-unity (the
//! oracle-checked ports); what rsf-unity lacks stays here or on `EntityEnv`. Never hand-write them.

pub use rsf_unity::arr::{V3, dot, eq, magnitude, mul, normalized, quat_angle, quat_eq, rotate};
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

/// `v * s`
pub fn scale(v: V3, s: f32) -> V3 {
    [v[0] * s, v[1] * s, v[2] * s]
}
