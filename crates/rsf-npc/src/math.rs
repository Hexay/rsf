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

/// `Mathf.Sign`: 1 for +0 and −0.
pub fn sign(x: f32) -> f32 {
    if x >= 0.0 { 1.0 } else { -1.0 }
}

/// `Mathf.Clamp`: below min → min, else above max → max (no panic when min > max).
pub fn clamp(v: f32, min: f32, max: f32) -> f32 {
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

/// `Mathf.Cos` / `Mathf.Sin`: managed `(float)Math.Cos((double)f)`.
pub fn mathf_cos(x: f32) -> f32 {
    f64::from(x).cos() as f32
}

pub fn mathf_sin(x: f32) -> f32 {
    f64::from(x).sin() as f32
}

/// `Quaternion.Euler(0, degrees, 0)` as (x, y, z, w): the radian product is managed, the native
/// ZXY compose with two identities leaves the half-angle sin/cos (f32 libm).
pub fn euler_y(degrees: f32) -> [f32; 4] {
    let rad = (f64::from(degrees) * f64::from(std::f32::consts::PI / 180.0)) as f32;
    let half = rad / 2.0;
    [0.0, half.sin(), 0.0, half.cos()]
}

/// `Vector3 * float`.
pub fn scale(v: V3, k: f32) -> V3 {
    [v[0] * k, v[1] * k, v[2] * k]
}
