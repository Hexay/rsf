//! Unity math the Gen1 layer adds to `rsf_ai::math` (Mono: double expression, f32 at each store
//! or float argument).

use rsf_ai::math::V3;

pub use rsf_ai::math::{move_towards_v, scale};
pub use rsf_unity::mathf::{clamp, cos as mathf_cos, sign, sin as mathf_sin};

/// `Vector3Ex.Distance2D`: `(a - b).MagnitudeXZ()`.
pub fn distance_2d(a: V3, b: V3) -> f32 {
    rsf_ai::math::magnitude_xz(rsf_ai::math::sub(a, b))
}

/// `Vector3Ex.Direction2D(aimAt, aimFrom)`.
pub fn direction_2d(at: V3, from: V3) -> V3 {
    rsf_ai::math::normalized([at[0] - from[0], 0.0, at[2] - from[2]])
}

/// `Quaternion.Euler(0, degrees, 0)` as (x, y, z, w).
pub fn euler_y(degrees: f32) -> [f32; 4] {
    rsf_unity::arr::arr4(rsf_unity::unity::euler(rsf_physics::v3(0.0, degrees, 0.0)))
}
