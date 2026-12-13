//! The reference side's view of a pose: Unity's own matrices for the object and the camera
//! (`refscene::camera`: render-texture projection, Y flipped) and the frame's globals by name.
//! Nothing here comes from rsf-game.

use super::pose::Pose;
use crate::refscene::camera::{CameraMats, M4, affine_inverse};
use crate::refscene::globals::SceneGlobals;
use crate::values;
use bevy::math::Mat4;
use fidelity::drawlist::Camera;
use std::collections::BTreeMap;

const SH: [&str; 7] = ["ambient_SHAr", "ambient_SHAg", "ambient_SHAb", "ambient_SHBr", "ambient_SHBg", "ambient_SHBb", "ambient_SHC"];

fn row_major(m: Mat4) -> M4 {
    m.transpose().to_cols_array_2d()
}

/// Unity flips the front face of a renderer whose transform has a negative determinant.
pub fn mirrored(p: &Pose) -> bool {
    p.scale.x * p.scale.y * p.scale.z < 0.0
}

pub fn globals(p: &Pose, (width, height): (u32, u32)) -> SceneGlobals {
    let camera = Camera {
        pos: p.camera.0.to_array(),
        rotation: p.camera.1.to_array(),
        fov_v: p.fov_v,
        width,
        height,
        near: p.near,
    };
    let t = p.seconds;
    let mut inputs: BTreeMap<String, [f32; 4]> = SH.iter().zip(p.sh).map(|(n, v)| (n.to_string(), v)).collect();
    // Unity's own probe names hold the same bands.
    let unity: Vec<_> = inputs.iter().map(|(n, v)| (n.replace("ambient_", "unity_"), *v)).collect();
    inputs.extend(unity);
    let [x, y, z] = p.light_dir;
    inputs.insert("_WorldSpaceLightPos0".into(), [x, y, z, 0.0]);
    inputs.insert("_Time".into(), [t / 20.0, t, t * 2.0, t * 3.0]);
    inputs.insert("_SinTime".into(), [(t / 8.0).sin(), (t / 4.0).sin(), (t / 2.0).sin(), t.sin()]);
    inputs.insert("_CosTime".into(), [(t / 8.0).cos(), (t / 4.0).cos(), (t / 2.0).cos(), t.cos()]);
    let mut g = SceneGlobals::new(&CameraMats::new(&camera, p.near, p.far), &inputs);
    let o2w = row_major(Mat4::from_scale_rotation_translation(p.scale, p.rotation, p.position));
    g.set("unity_ObjectToWorld", values::mat(o2w));
    g.set("unity_WorldToObject", values::mat(affine_inverse(&o2w)));
    g.set("unity_WorldTransformParams", vec![[0.0, 0.0, 0.0, if mirrored(p) { -1.0 } else { 1.0 }]]);
    g
}
