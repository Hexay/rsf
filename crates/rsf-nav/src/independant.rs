//! `IndependantNavmesh`'s nav-space transforms (a navmesh baked on a moving parent: ships, trains),
//! and `RustNavigation.EnsureNewNavmesh`. The matrices are the host's (`transform.worldToLocalMatrix`,
//! `localToWorldMatrix`, and `Matrix4x4.inverse`, which is native).

use crate::navigation::{NavLog, log_error};

/// `Matrix4x4`, row-major `m[row][col]`.
pub type Matrix = [[f32; 4]; 4];
type V3 = [f32; 3];

fn w(x: f32) -> f64 {
    f64::from(x)
}

// TODO(exact): Env → rsf_server::math::unity (no Matrix4x4 port there yet; hand-written, unchecked)
/// `Matrix4x4.MultiplyPoint3x4`.
pub fn multiply_point_3x4(m: &Matrix, p: V3) -> V3 {
    std::array::from_fn(|r| (w(m[r][0]) * w(p[0]) + w(m[r][1]) * w(p[1]) + w(m[r][2]) * w(p[2]) + w(m[r][3])) as f32)
}

// TODO(exact): Env → rsf_server::math::unity (no Matrix4x4 port there yet; hand-written, unchecked)
/// `Matrix4x4.MultiplyVector`.
pub fn multiply_vector(m: &Matrix, v: V3) -> V3 {
    std::array::from_fn(|r| (w(m[r][0]) * w(v[0]) + w(m[r][1]) * w(v[1]) + w(m[r][2]) * w(v[2])) as f32)
}

/// port: Rust.Ai.Gen2.Nav.RustNavigation.EnsureNewNavmesh — `use_unity_navmesh` = `AI.useUnityNavmesh`.
pub fn ensure_new_navmesh(log: &impl NavLog, use_unity_navmesh: bool) -> bool {
    if use_unity_navmesh {
        log_error(log, "Trying to use new navmesh despite -useOldNavmesh being set on server boot.");
    }
    !use_unity_navmesh
}

/// An `IndependantNavmesh` component's transform state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Independant {
    pub can_move: bool,
    pub build_time_transform: Matrix,
    /// `buildTimeTransform.inverse`.
    pub build_time_inverse: Matrix,
    /// `transform.worldToLocalMatrix` / `localToWorldMatrix`, now.
    pub world_to_local: Matrix,
    pub local_to_world: Matrix,
}

impl Independant {
    fn moves(&self, log: &impl NavLog, use_unity: bool) -> bool {
        ensure_new_navmesh(log, use_unity) && self.can_move
    }

    /// port: Rust.Ai.Gen2.Nav.IndependantNavmesh.TransformPointFromWorldSpaceToNavSpace
    pub fn point_world_to_nav(&self, log: &impl NavLog, use_unity: bool, p: V3) -> V3 {
        if !self.moves(log, use_unity) {
            return p;
        }
        multiply_point_3x4(&self.build_time_transform, multiply_point_3x4(&self.world_to_local, p))
    }

    /// port: Rust.Ai.Gen2.Nav.IndependantNavmesh.TransformPointFromNavSpaceToWorldSpace
    pub fn point_nav_to_world(&self, log: &impl NavLog, use_unity: bool, p: V3) -> V3 {
        if !self.moves(log, use_unity) {
            return p;
        }
        multiply_point_3x4(&self.local_to_world, multiply_point_3x4(&self.build_time_inverse, p))
    }

    /// port: Rust.Ai.Gen2.Nav.IndependantNavmesh.TransformDirectionFromNavSpaceToWorldSpace
    pub fn direction_nav_to_world(&self, log: &impl NavLog, use_unity: bool, d: V3) -> V3 {
        if !self.moves(log, use_unity) {
            return d;
        }
        multiply_vector(&self.local_to_world, multiply_vector(&self.build_time_inverse, d))
    }

    /// port: Rust.Ai.Gen2.Nav.IndependantNavmesh.TransformDirectionFromWorldSpaceToNavSpace
    pub fn direction_world_to_nav(&self, log: &impl NavLog, use_unity: bool, d: V3) -> V3 {
        if !self.moves(log, use_unity) {
            return d;
        }
        multiply_vector(&self.build_time_transform, multiply_vector(&self.world_to_local, d))
    }
}
