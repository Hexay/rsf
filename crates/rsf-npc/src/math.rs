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

/// `Vector3.MoveTowards`: a step of `max` along the delta, or the target.
// TODO(exact): no rsf-unity Vector3.MoveTowards port; mirrors rsf-server events/cargo/crane/movement.rs
pub fn move_towards_v(current: V3, target: V3, max: f32) -> V3 {
    let w = f64::from;
    let d = [target[0] - current[0], target[1] - current[1], target[2] - current[2]];
    let sq = (w(d[0]) * w(d[0]) + w(d[1]) * w(d[1]) + w(d[2]) * w(d[2])) as f32;
    if sq == 0.0 || (max >= 0.0 && w(sq) <= w(max) * w(max)) {
        return target;
    }
    let n = w(sq).sqrt() as f32;
    let step = |c: f32, d: f32| (w(c) + w(d) / w(n) * w(max)) as f32;
    [step(current[0], d[0]), step(current[1], d[1]), step(current[2], d[2])]
}

/// `Vector3 * float`.
pub fn scale(v: V3, k: f32) -> V3 {
    [v[0] * k, v[1] * k, v[2] * k]
}
