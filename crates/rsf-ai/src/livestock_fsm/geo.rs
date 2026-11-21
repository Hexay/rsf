//! The `Vector3Ex` / `Quaternion` helpers the livestock bodies use.

use crate::math::{self, V3};

/// `RustNavMeshAgent.Speeds`.
pub mod gait {
    use crate::animal::env::Gait;
    pub const SNEAK: Gait = 0;
    pub const WALK: Gait = 1;
    pub const JOG: Gait = 2;
    pub const RUN: Gait = 3;
    pub const SPRINT: Gait = 4;
}

/// `Vector3Ex.NormalizeXZ`: `new Vector2(x, z).normalized.XZ3D()`.
// TODO(exact): Vector2.normalized taken as rsf-unity's Vector3.normalized of (x, 0, z)
pub fn normalize_xz(v: V3) -> V3 {
    math::normalize_xz(v)
}

/// `Vector3Ex.MagnitudeXZ`: `Mathf.Sqrt(x * x + z * z)`.
// TODO(exact): Mono float widening of x * x + z * z unchecked
pub fn magnitude_xz(v: V3) -> f32 {
    (v[0] * v[0] + v[2] * v[2]).sqrt()
}

/// `Quaternion.Euler(0, degrees, 0) * v`.
pub fn yaw(degrees: f32, v: V3) -> V3 {
    let q = rsf_unity::unity::euler(rsf_unity::arr::vec3([0.0, degrees, 0.0]));
    math::rotate(rsf_unity::arr::arr4(q), v)
}

/// port: Eqs.NearestBeyond
/// `candidates` = (index, position; None = null or destroyed); returns the index and `distanceSqr`.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn nearest_beyond(candidates: impl IntoIterator<Item = (usize, Option<V3>)>, from: V3, beyond_sqr: f32) -> (Option<usize>, f32) {
    let mut result = None;
    let mut best = f32::MAX;
    for (i, p) in candidates {
        let Some(p) = p else { continue };
        let d = math::sqr_magnitude(math::sub(p, from));
        if !(d <= beyond_sqr) && !(d >= best) {
            result = Some(i);
            best = d;
        }
    }
    (result, best)
}

pub fn scale(v: V3, s: f32) -> V3 {
    [v[0] * s, v[1] * s, v[2] * s]
}

#[cfg(test)]
mod tests {
    use super::nearest_beyond;

    #[test]
    fn nearest_beyond_walks_outward_skipping_gone() {
        let c = [Some([3.0, 0.0, 0.0]), None, Some([1.0, 0.0, 0.0]), Some([2.0, 0.0, 0.0])];
        let (i, d) = nearest_beyond(c.iter().copied().enumerate(), [0.0; 3], -1.0);
        assert_eq!((i, d), (Some(2), 1.0));
        let (i, d) = nearest_beyond(c.iter().copied().enumerate(), [0.0; 3], d);
        assert_eq!((i, d), (Some(3), 4.0));
        let (i, d) = nearest_beyond(c.iter().copied().enumerate(), [0.0; 3], 9.0);
        assert_eq!((i, d), (None, f32::MAX));
    }
}
