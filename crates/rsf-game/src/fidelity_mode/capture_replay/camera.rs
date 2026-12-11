//! The captured main camera: Unity's view matrix and GPU projection turned into a Bevy camera
//! transform, vertical FOV, clip planes and frame size.

use super::capture::SceneValues;
use bevy::prelude::*;

/// Unity's `worldToCameraMatrix` maps its left-handed world into a right-handed, -z forward
/// view space, which is Bevy's camera convention, so with Bevy world = `MIRROR` x Unity world
/// the Bevy camera-to-world is `MIRROR` x V^-1 (a proper rotation: both factors flip handedness).
const MIRROR: Mat4 = Mat4::from_cols(Vec4::X, Vec4::Y, Vec4::NEG_Z, Vec4::W);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CapturedCamera {
    pub transform: Transform,
    /// Vertical, radians.
    pub fov: f32,
    pub near: f32,
    pub far: f32,
    pub size: Option<[u32; 2]>,
}

/// A float4x4 from its four registers (columns).
fn mat(regs: &[[f32; 4]]) -> Option<Mat4> {
    let c: Vec<Vec4> = regs.iter().take(4).map(|r| Vec4::from_array(*r)).collect();
    let m = Mat4::from_cols(*c.first()?, *c.get(1)?, *c.get(2)?, *c.get(3)?);
    m.is_finite().then_some(m)
}

/// The Bevy camera transform for a Unity view matrix.
pub fn transform_from_view(view: Mat4) -> Transform {
    Transform::from_matrix(MIRROR * view.inverse())
}

/// (vertical FOV, aspect) of a perspective GPU projection; None if `p` is not one (a shadow
/// caster's view-projection times the camera's inverse view is not).
pub fn perspective(p: Mat4) -> Option<(f32, f32)> {
    let (sx, sy) = (p.x_axis.x, p.y_axis.y);
    let off = [p.x_axis.y, p.x_axis.z, p.x_axis.w, p.y_axis.x, p.y_axis.z, p.y_axis.w, p.w_axis.w];
    let tol = 1e-3 * sy.abs().max(1.0);
    let ok = sy.abs() > 1e-3 && off.iter().all(|v| v.abs() < tol) && (p.z_axis.w.abs() - 1.0).abs() < 1e-3;
    ok.then(|| (2.0 * (1.0 / sy.abs()).atan(), sy.abs() / sx.abs()))
}

fn camera_pos(s: &SceneValues) -> Option<Vec3> {
    s.v3("_WorldSpaceCameraPos").map(Vec3::from_array)
}

/// The main camera's view: the captured `unity_MatrixV` whose eye is `_WorldSpaceCameraPos`.
fn main_view(s: &SceneValues) -> Option<Mat4> {
    let eye = camera_pos(s)?;
    s.registers
        .get("unity_MatrixV")?
        .iter()
        .filter_map(|r| mat(r))
        .map(|v| (v, v.inverse().w_axis.truncate().distance(eye)))
        .filter(|(_, d)| *d < 0.01)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(v, _)| v)
}

/// The first captured view-projection that is the main view times a perspective projection.
fn main_projection(s: &SceneValues, view: Mat4) -> Option<(f32, f32)> {
    let inv = view.inverse();
    ["unity_MatrixVP", "_ViewProjMatrix", "_Water_CameraViewProj"]
        .iter()
        .filter_map(|n| s.registers.get(*n))
        .flatten()
        .filter_map(|r| mat(r))
        .find_map(|vp| perspective(vp * inv))
}

impl CapturedCamera {
    /// `fallback_fov` (radians) when no captured view-projection decodes.
    pub fn from_values(s: &SceneValues, fallback_fov: f32) -> Result<Self, String> {
        let view = main_view(s).ok_or("no unity_MatrixV at _WorldSpaceCameraPos (runtime.json without registers? re-run shader-oracle runtime)")?;
        let fov = main_projection(s, view).map_or(fallback_fov, |(f, _)| f);
        let pp = s.get("_ProjectionParams").unwrap_or([1.0, 0.1, 1000.0, 0.0]);
        let size = s
            .get("_ScreenParams")
            .filter(|v| v[0] >= 1.0 && v[1] >= 1.0)
            .map(|v| [v[0] as u32, v[1] as u32]); // as-ok: render
        Ok(Self {
            transform: transform_from_view(view),
            fov,
            near: pp[1],
            far: pp[2],
            size,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert;

    /// A Unity camera at `pos` with Euler (pitch, yaw, 0) gives the Bevy camera the director's
    /// scene placement builds (`convert::euler_degrees` + `convert::position`).
    #[test]
    fn unity_view_matches_scene_placement() {
        for (pitch, yaw) in [(0.0f32, 180.0f32), (10.0, 0.0), (5.0, 270.0), (-20.0, 33.0)] {
            let pos = Vec3::new(30.0, 6.23, 45.0);
            let q = Quat::from_euler(EulerRot::YXZ, yaw.to_radians(), pitch.to_radians(), 0.0);
            let unity_cam = Mat4::from_rotation_translation(q, pos);
            let view = MIRROR * unity_cam.inverse();
            let t = transform_from_view(view);
            let want_pos = Vec3::from_array(convert::position(pos.to_array()));
            let want_rot = convert::euler_degrees([pitch, yaw, 0.0]);
            assert!(t.translation.distance(want_pos) < 1e-4, "{t:?}");
            assert!(t.rotation.angle_between(want_rot) < 1e-4, "{pitch} {yaw}: {t:?}");
        }
    }

    #[test]
    fn decodes_reversed_z_projection() {
        let (fov, aspect, n, f) = (90f32.to_radians(), 1366.0 / 768.0, 0.05, 1222.0);
        let sy = 1.0 / (fov / 2.0).tan();
        // D3D reversed-Z GPU projection with a render-target y flip.
        let p = Mat4::from_cols(
            Vec4::new(sy / aspect, 0.0, 0.0, 0.0),
            Vec4::new(0.0, -sy, 0.0, 0.0),
            Vec4::new(0.0, 0.0, n / (f - n), -1.0),
            Vec4::new(0.0, 0.0, f * n / (f - n), 0.0),
        );
        let (got_fov, got_aspect) = perspective(p).unwrap_or_default();
        assert!((got_fov - fov).abs() < 1e-5 && (got_aspect - aspect).abs() < 1e-4);
        let shadow = Mat4::from_cols(Vec4::X * 0.1, Vec4::Y * 0.1, Vec4::Z * -0.01, Vec4::W);
        assert!(perspective(shadow).is_none());
    }
}
