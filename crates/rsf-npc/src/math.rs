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
