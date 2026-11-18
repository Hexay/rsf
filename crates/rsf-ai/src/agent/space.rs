//! A moving independent navmesh's nav space (`IndependantNavmesh.Transform*`, `canMove`): the mesh
//! is built in world space at `buildTimeTransform`; nav ↔ world goes through the transform's
//! current local space, two Mono `MultiplyPoint3x4`/`MultiplyVector` calls each way.

use crate::math::V3;
use rsf_nav::build::tile::Mat4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavSpace {
    /// `buildTimeTransform`.
    pub build: Mat4,
    /// `buildTimeTransform.inverse`.
    pub build_inv: Mat4,
    /// `transform.localToWorldMatrix` now.
    pub local_to_world: Mat4,
    /// `transform.worldToLocalMatrix` now.
    pub world_to_local: Mat4,
}

fn point(m: &Mat4, p: V3) -> V3 {
    let v = rsf_nav::build::tile::mul_point(m, p);
    [v.x, v.y, v.z]
}

/// `Matrix4x4.MultiplyVector` (one double expression per component).
fn vector(m: &Mat4, d: V3) -> V3 {
    let r = |k: usize| (f64::from(m[0][k]) * f64::from(d[0]) + f64::from(m[1][k]) * f64::from(d[1]) + f64::from(m[2][k]) * f64::from(d[2])) as f32;
    [r(0), r(1), r(2)]
}

impl NavSpace {
    /// `TransformPointFromNavSpaceToWorldSpace`.
    pub fn to_world(&self, p: V3) -> V3 {
        point(&self.local_to_world, point(&self.build_inv, p))
    }

    /// `TransformPointFromWorldSpaceToNavSpace`.
    pub fn to_nav(&self, p: V3) -> V3 {
        point(&self.build, point(&self.world_to_local, p))
    }

    /// `TransformDirectionFromNavSpaceToWorldSpace`.
    pub fn dir_to_world(&self, d: V3) -> V3 {
        vector(&self.local_to_world, vector(&self.build_inv, d))
    }

    /// `TransformDirectionFromWorldSpaceToNavSpace`.
    pub fn dir_to_nav(&self, d: V3) -> V3 {
        vector(&self.build, vector(&self.world_to_local, d))
    }
}

/// `Agent.NavToWorldSpace` / `WorldToNavSpace` / directions: identity off a moving mesh.
pub fn to_world(s: Option<&NavSpace>, p: V3) -> V3 {
    s.map_or(p, |s| s.to_world(p))
}

pub fn to_nav(s: Option<&NavSpace>, p: V3) -> V3 {
    s.map_or(p, |s| s.to_nav(p))
}

pub fn dir_to_world(s: Option<&NavSpace>, d: V3) -> V3 {
    s.map_or(d, |s| s.dir_to_world(d))
}

pub fn dir_to_nav(s: Option<&NavSpace>, d: V3) -> V3 {
    s.map_or(d, |s| s.dir_to_nav(d))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: Mat4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

    #[test]
    fn moved_ship_carries_nav_points() {
        let build = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [10.0, 0.0, 5.0, 1.0]];
        let build_inv = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [-10.0, 0.0, -5.0, 1.0]];
        // the ship moved +3 on x since its build
        let now = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [13.0, 0.0, 5.0, 1.0]];
        let now_inv = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [-13.0, 0.0, -5.0, 1.0]];
        let s = NavSpace { build, build_inv, local_to_world: now, world_to_local: now_inv };
        assert_eq!(s.to_world([11.0, 1.0, 6.0]), [14.0, 1.0, 6.0]);
        assert_eq!(s.to_nav([14.0, 1.0, 6.0]), [11.0, 1.0, 6.0]);
        assert_eq!(s.dir_to_world([0.0, 0.0, 1.0]), [0.0, 0.0, 1.0]);
        let still = NavSpace { build: ID, build_inv: ID, local_to_world: ID, world_to_local: ID };
        assert_eq!(to_world(Some(&still), [1.0, 2.0, 3.0]), [1.0, 2.0, 3.0]);
    }
}
