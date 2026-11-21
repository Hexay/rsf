//! Unity math the Gen1 layer adds to `rsf_ai::math` (Mono: double expression, f32 at each store
//! or float argument).

use rsf_ai::math::V3;

/// `Vector3Ex.Distance2D`: the difference is stored as a Vector3, `MagnitudeXZ` passes the sum to
/// `Mathf.Sqrt` as a float.
pub fn distance_2d(a: V3, b: V3) -> f32 {
    let (x, z) = (a[0] - b[0], a[2] - b[2]);
    let sq = (f64::from(x) * f64::from(x) + f64::from(z) * f64::from(z)) as f32;
    f64::from(sq).sqrt() as f32
}

/// `Vector3Ex.Direction2D(aimAt, aimFrom)`.
pub fn direction_2d(at: V3, from: V3) -> V3 {
    rsf_ai::math::normalized([at[0] - from[0], 0.0, at[2] - from[2]])
}

pub use rsf_unity::mathf::{clamp, sign};

/// `Mathf.Cos` / `Mathf.Sin`: managed `(float)Math.Cos((double)f)`.
// TODO(exact): no rsf-unity Mathf.Cos/Sin port
pub fn mathf_cos(x: f32) -> f32 {
    f64::from(x).cos() as f32
}

pub fn mathf_sin(x: f32) -> f32 {
    f64::from(x).sin() as f32
}

/// `Quaternion.Euler(0, degrees, 0)` as (x, y, z, w).
pub fn euler_y(degrees: f32) -> [f32; 4] {
    rsf_unity::arr::arr4(rsf_unity::unity::euler(rsf_physics::v3(0.0, degrees, 0.0)))
}

/// `Vector3 * float`.
pub fn scale(v: V3, k: f32) -> V3 {
    [v[0] * k, v[1] * k, v[2] * k]
}
