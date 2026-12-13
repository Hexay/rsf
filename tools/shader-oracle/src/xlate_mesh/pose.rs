//! Where `xlate-mesh` puts a mesh and looks at it from.

use bevy::math::{Mat3, Quat, Vec3};
use rsf_assets::typed;

/// An object and a camera in Unity space, and the frame's lighting inputs.
pub struct Pose {
    pub label: &'static str,
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
    /// Position and rotation (forward = +z).
    pub camera: (Vec3, Quat),
    /// Degrees.
    pub fov_v: f32,
    pub near: f32,
    pub far: f32,
    pub sh: [[f32; 4]; 7],
    pub light_dir: [f32; 3],
    pub seconds: f32,
}

/// View directions tried in turn until the mesh covers enough of the target (a one-sided plane
/// shows from one side only).
pub const VIEWS: [[f32; 3]; 4] = [[-0.55, -0.4, 0.73], [0.6, -0.5, -0.62], [0.25, 0.8, 0.55], [-0.7, 0.45, -0.55]];

/// An object of local bounds (centre, extent) under a transform, framed along `view`.
fn framed(label: &'static str, (position, rotation, scale): (Vec3, Quat, Vec3), bounds: [[f32; 3]; 2], view: [f32; 3]) -> Pose {
    let centre = position + rotation * (scale * Vec3::from_array(bounds[0]));
    let radius = (scale * Vec3::from_array(bounds[1])).length().max(1e-3);
    let forward = Vec3::from_array(view).normalize();
    let right = Vec3::Y.cross(forward).normalize();
    Pose {
        label,
        position,
        rotation,
        scale,
        camera: (centre - forward * radius * 2.6, Quat::from_mat3(&Mat3::from_cols(right, forward.cross(right), forward))),
        fov_v: 50.0,
        near: (radius * 0.05).max(0.01),
        far: radius * 40.0,
        sh: [0.07, 0.11, 0.19, 0.02, -0.03, 0.05, 0.04].map(|v| [v * 0.3, -v * 0.2, v * 0.1, v * 4.0]),
        light_dir: [0.36, 0.8, 0.48],
        seconds: 12.5,
    }
}

/// Two poses framing a mesh of bounds `aabb` along `view`: rotated and unevenly scaled, and the
/// same turned over by a negative scale (Unity flips such a renderer's winding).
pub fn poses(aabb: &typed::Aabb, view: [f32; 3]) -> [Pose; 2] {
    [("rotated", 1.0), ("mirrored", -1.0)].map(|(label, sx)| {
        let rotation = Quat::from_axis_angle(Vec3::new(0.3, 0.8, -0.5).normalize(), 1.1);
        let placed = (Vec3::new(40.0, 12.0, -25.0), rotation, Vec3::new(1.3 * sx, 0.9, 1.1));
        framed(label, placed, [aabb.center, aabb.extent], view)
    })
}

/// A skinned mesh, already in world space with `bounds` (centre, extent), framed along `view`.
pub fn skinned(bounds: [[f32; 3]; 2], view: [f32; 3]) -> Pose {
    framed("posed", (Vec3::ZERO, Quat::IDENTITY, Vec3::ONE), bounds, view)
}
