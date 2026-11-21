//! The managed Unity math the states use, on `[f32; 3]`: Unity built-ins come from rsf-unity (the
//! oracle-checked ports); what stays here is Facepunch's (`NavVector3`, `Mathx`).

pub use rsf_unity::arr::{V3, add, angle, cross, distance, div, dot, magnitude, normalized, plane3, quat_angle, rotate, scale, sqr_magnitude, sub};
pub use rsf_unity::arr::eq as approx_eq;
pub use rsf_unity::arr::move_towards as move_towards_v;
pub use rsf_unity::mathf::{approximately, clamp01, floor_to_int, move_towards, round_to_int, smooth_damp};
pub use rsf_unity::mathf::{inverse_lerp_exact as inverse_lerp, lerp_exact as lerp};

fn w(x: f32) -> f64 {
    f64::from(x)
}

/// `NavVector3.NormalizeXZ`: `new Vector3(x, 0, z).normalized`.
pub fn normalize_xz(v: V3) -> V3 {
    normalized([v[0], 0.0, v[2]])
}

/// `NavVector3.DistanceXZ`: `Vector3.Distance` of both `Flat()`s.
pub fn distance_xz(a: V3, b: V3) -> f32 {
    distance([a[0], 0.0, a[2]], [b[0], 0.0, b[2]])
}

/// `Vector3Ex.NormalizeXZ`: `new Vector2(x, z).normalized.XZ3D()` (not NavVector3's [`normalize_xz`]).
pub fn normalize_xz_2d(v: V3) -> V3 {
    let (x, z) = rsf_unity::unity::normalized_2(v[0], v[2]);
    [x, 0.0, z]
}

/// `Vector3Ex.MagnitudeXZ`: `Mathf.Sqrt(x * x + z * z)`, the sum narrowed to its float argument.
pub fn magnitude_xz(v: V3) -> f32 {
    let sq = (w(v[0]) * w(v[0]) + w(v[2]) * w(v[2])) as f32;
    w(sq).sqrt() as f32
}

/// `Mathx.RemapValClamped`.
pub fn remap_clamped(v: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    if a == b {
        return if v - b >= 0.0 { d } else { c };
    }
    let t = clamp01(((w(v) - w(a)) / (w(b) - w(a))) as f32);
    (w(c) + (w(d) - w(c)) * w(t)) as f32
}
