//! Unity's built-in shader constants for a translated draw, from Bevy's view and transform.
//! Meshes stay in Bevy space (Unity's with z negated) and the mirror is folded into the
//! matrices: docs/client/MATERIALS-XLATE.md § Spaces.

use bevy::math::{Mat4, Vec3, Vec4};

/// Unity space <-> Bevy space.
const MIRROR: Mat4 = Mat4::from_cols(Vec4::X, Vec4::Y, Vec4::NEG_Z, Vec4::W);
/// TODO: a stand-in far plane (Bevy's projection has none; the client camera's is not read yet).
const FAR: f32 = 4000.0;

/// Which constant buffers a value lives in decide how often they are rewritten.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    View,
    Draw,
}

pub struct ViewConstants {
    view_proj: Mat4,
    view: Mat4,
    inv_view: Mat4,
    proj: Mat4,
    camera: Vec3,
    near: f32,
    size: (f32, f32),
    seconds: f32,
}

impl ViewConstants {
    pub fn new(clip_from_world: Mat4, world_from_view: Mat4, clip_from_view: Mat4, size: (u32, u32), seconds: f32) -> Self {
        Self {
            view_proj: clip_from_world * MIRROR,
            view: world_from_view.inverse() * MIRROR,
            inv_view: MIRROR * world_from_view,
            proj: clip_from_view,
            camera: world_from_view.w_axis.truncate() * Vec3::new(1.0, 1.0, -1.0),
            // Infinite reverse-z perspective keeps the near plane here.
            near: clip_from_view.w_axis.z,
            size: (size.0 as f32, size.1 as f32),
            seconds,
        }
    }
}

pub struct DrawConstants {
    object_to_world: Mat4,
    world_to_object: Mat4,
    /// Unity's odd-negative-scale sign, negated: our tangents carry the opposite handedness.
    handedness: f32,
}

impl DrawConstants {
    pub fn new(world_from_local: Mat4) -> Self {
        Self {
            object_to_world: MIRROR * world_from_local,
            world_to_object: world_from_local.inverse() * MIRROR,
            handedness: if flipped(world_from_local) { 1.0 } else { -1.0 },
        }
    }
}

/// A transform that turns the winding over.
pub fn flipped(world_from_local: Mat4) -> bool {
    world_from_local.determinant() < 0.0
}

fn mat(m: Mat4) -> Vec<[f32; 4]> {
    m.to_cols_array_2d().to_vec()
}

fn view_value(name: &str, v: &ViewConstants) -> Option<Vec<[f32; 4]>> {
    let (w, h) = v.size;
    let t = v.seconds;
    let zx = FAR / v.near - 1.0;
    Some(match name {
        "unity_MatrixVP" => mat(v.view_proj),
        "unity_MatrixV" => mat(v.view),
        "unity_MatrixInvV" => mat(v.inv_view),
        "unity_MatrixP" | "glstate_matrix_projection" => mat(v.proj),
        "unity_CameraToWorld" => mat(v.inv_view * MIRROR),
        "unity_WorldToCamera" => mat(MIRROR * v.view),
        "_WorldSpaceCameraPos" | "_ActualWorldSpaceCameraPos" => vec![v.camera.extend(1.0).to_array()],
        "_ProjectionParams" => vec![[1.0, v.near, FAR, 1.0 / FAR]],
        "_ZBufferParams" => vec![[zx, 1.0, zx / FAR, 1.0 / FAR]],
        "_ScreenParams" => vec![[w, h, 1.0 + 1.0 / w, 1.0 + 1.0 / h]],
        "_Time" => vec![[t / 20.0, t, t * 2.0, t * 3.0]],
        "_SinTime" => vec![[(t / 8.0).sin(), (t / 4.0).sin(), (t / 2.0).sin(), t.sin()]],
        "_CosTime" => vec![[(t / 8.0).cos(), (t / 4.0).cos(), (t / 2.0).cos(), t.cos()]],
        _ => return None,
    })
}

fn draw_value(name: &str, d: &DrawConstants) -> Option<Vec<[f32; 4]>> {
    Some(match name {
        "unity_ObjectToWorld" => mat(d.object_to_world),
        "unity_WorldToObject" => mat(d.world_to_object),
        "unity_WorldTransformParams" => vec![[0.0, 0.0, 0.0, d.handedness]],
        _ => return None,
    })
}

/// Constants that are the same for every view and draw (as shader-oracle's sweep sets them).
fn fixed_value(name: &str) -> Option<Vec<[f32; 4]>> {
    Some(match name {
        "unity_SpecCube0_HDR" | "unity_SpecCube1_HDR" => vec![[1.0, 1.0, 0.0, 0.0]],
        "_WorldSpaceLightPos0" => vec![[0.0, 1.0, 0.0, 0.0]],
        "unity_RenderingLayer" => vec![[f32::from_bits(1), 0.0, 0.0, 0.0]],
        _ => return None,
    })
}

/// The built-in `name` for this view and draw; None = a material constant (or zero).
pub fn value(name: &str, view: &ViewConstants, draw: &DrawConstants) -> Option<Vec<[f32; 4]>> {
    view_value(name, view).or_else(|| draw_value(name, draw)).or_else(|| fixed_value(name))
}

const PROBE_VIEW: ViewConstants = ViewConstants {
    view_proj: Mat4::IDENTITY,
    view: Mat4::IDENTITY,
    inv_view: Mat4::IDENTITY,
    proj: Mat4::IDENTITY,
    camera: Vec3::ZERO,
    near: 1.0,
    size: (1.0, 1.0),
    seconds: 0.0,
};

/// Whether `name` changes per view or per draw; None = neither.
pub fn kind(name: &str) -> Option<Kind> {
    if view_value(name, &PROBE_VIEW).is_some() {
        return Some(Kind::View);
    }
    let draw = DrawConstants::new(Mat4::IDENTITY);
    draw_value(name, &draw).map(|_| Kind::Draw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_folds_into_the_matrices() {
        // A Bevy-space point through unity_ObjectToWorld lands in Unity space (z negated).
        let world = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0));
        let d = DrawConstants::new(world);
        let p = d.object_to_world * Vec4::new(0.0, 0.0, 1.0, 1.0);
        assert_eq!(p, Vec4::new(1.0, 2.0, -4.0, 1.0));
        assert_eq!(d.world_to_object * p, Vec4::new(0.0, 0.0, 1.0, 1.0));
        // And unity_MatrixVP takes it to where Bevy's own view-projection puts the Bevy point.
        // Bevy's infinite reverse-z perspective, near 0.1.
        let clip = Mat4::from_cols(
            Vec4::new(1.2, 0.0, 0.0, 0.0),
            Vec4::new(0.0, 1.8, 0.0, 0.0),
            Vec4::new(0.0, 0.0, 0.0, -1.0),
            Vec4::new(0.0, 0.0, 0.1, 0.0),
        );
        let v = ViewConstants::new(clip, Mat4::IDENTITY, clip, (64, 64), 0.0);
        assert!((v.view_proj * p - clip * Vec4::new(1.0, 2.0, 4.0, 1.0)).length() < 1e-5);
        assert!((v.near - 0.1).abs() < 1e-6);
    }

    #[test]
    fn handedness_follows_the_determinant() {
        assert_eq!(DrawConstants::new(Mat4::IDENTITY).handedness, -1.0);
        let mirrored = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
        assert_eq!(DrawConstants::new(mirrored).handedness, 1.0);
        assert!(flipped(mirrored));
    }

    #[test]
    fn names_sort_by_what_changes_them() {
        assert_eq!(kind("unity_MatrixVP"), Some(Kind::View));
        assert_eq!(kind("unity_ObjectToWorld"), Some(Kind::Draw));
        assert_eq!(kind("_Color"), None);
        assert_eq!(kind("unity_LODFade"), None);
    }
}
