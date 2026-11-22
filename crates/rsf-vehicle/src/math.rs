//! `Mathf` / `Vector3` / `Quaternion` on arrays: Unity built-ins come from rsf-unity (the
//! oracle-checked ports); what rsf-unity lacks stays here or on `EntityEnv`. Never hand-write them.

pub use rsf_unity::arr::{V3, distance_2d, dot, eq, magnitude, mul, normalized, project_on_plane, quat_angle, quat_eq, rotate};
pub use rsf_unity::mathf::{clamp, clamp01, floor_to_int, pow, round_to_int};
pub use rsf_unity::mathf::{inverse_lerp_exact as inverse_lerp, lerp_exact as lerp, move_towards};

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
