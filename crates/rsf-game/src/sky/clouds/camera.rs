//! The camera as vanilla's cloud kernels see it: Unity world space and the render-texture
//! projection (Y flipped, reversed Z, row 0 = scene bottom), as `shader-oracle reference` builds
//! it (its refscene/camera.rs), with vanilla's clip planes.

use crate::convert;
use bevy::math::{Mat4, Quat, Vec3};
use bevy::prelude::GlobalTransform;

/// The main camera's clip planes in the 26140533 state capture (`Camera.nearClipPlane` /
/// `farClipPlane`; far follows the client's draw distance setting).
pub const VANILLA_NEAR: f32 = 0.05;
pub const VANILLA_FAR: f32 = 1222.0;

pub struct UnityCamera {
    pub pos: Vec3,
    /// GPU projection (`GL.GetGPUProjectionMatrix(proj, true)`).
    pub proj: Mat4,
    /// `worldToCameraMatrix` (looks down -z).
    pub view: Mat4,
    pub view_proj: Mat4,
}

impl UnityCamera {
    pub fn new(t: &GlobalTransform, fov_v: f32, aspect: f32) -> Self {
        let (_, rot, eye) = t.to_scale_rotation_translation();
        let pos = Vec3::from_array(convert::position(eye.to_array()));
        let q: Quat = convert::rotation(rot.to_array());
        let mut view = Mat4::from_rotation_translation(q, pos).inverse();
        view = Mat4::from_cols_array_2d(&view.to_cols_array_2d().map(|c| [c[0], c[1], -c[2], c[3]]));
        let f = 1.0 / (fov_v * 0.5).tan();
        let (n, far) = (VANILLA_NEAR, VANILLA_FAR);
        let proj = Mat4::from_cols_array_2d(&[
            [f / aspect, 0.0, 0.0, 0.0],
            [0.0, -f, 0.0, 0.0],
            [0.0, 0.0, n / (far - n), -1.0],
            [0.0, 0.0, n * far / (far - n), 0.0],
        ]);
        Self {
            pos,
            proj,
            view,
            view_proj: proj * view,
        }
    }

    /// `_CamProjInv` / `_CameraInvViewProj`: clip -> world.
    pub fn clip_to_world(&self) -> Mat4 {
        self.view_proj.inverse()
    }
}
