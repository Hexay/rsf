//! Unity's built-in shader constants for a translated draw, from Bevy's view and transform.
//! Meshes stay in Bevy space (Unity's with z negated); the vertex stage un-mirrors what it reads
//! and the view matrices carry the mirror back: docs/client/MATERIALS-XLATE.md § Spaces.

use bevy::math::{Mat4, Vec3, Vec4};

/// Unity space <-> Bevy space.
const MIRROR: Mat4 = Mat4::from_cols(Vec4::X, Vec4::Y, Vec4::NEG_Z, Vec4::W);

/// Which constant buffers a value lives in decide how often they are rewritten.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    View,
    Draw,
}

/// What every view of a frame shares: the clock and RRP's lighting inputs, in Unity space.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub seconds: f32,
    /// `ambient_SHAr, SHAg, SHAb, SHBr, SHBg, SHBb, SHC`.
    pub sh: [Vec4; 7],
    /// Towards the light.
    pub light_dir: Vec3,
}

impl Frame {
    pub const DARK: Self = Self {
        seconds: 0.0,
        sh: [Vec4::ZERO; 7],
        light_dir: Vec3::Y,
    };
}

pub struct ViewConstants {
    view_proj: Mat4,
    view: Mat4,
    inv_view: Mat4,
    proj: Mat4,
    camera: Vec3,
    near: f32,
    far: f32,
    size: (f32, f32),
    frame: Frame,
}

impl ViewConstants {
    /// `far`: the far clip vanilla's camera of this view has (Bevy's projection is infinite).
    pub fn new(clip_from_world: Mat4, world_from_view: Mat4, clip_from_view: Mat4, size: (u32, u32), far: f32, frame: Frame) -> Self {
        Self {
            view_proj: clip_from_world * MIRROR,
            view: world_from_view.inverse() * MIRROR,
            inv_view: MIRROR * world_from_view,
            proj: clip_from_view,
            camera: world_from_view.w_axis.truncate() * Vec3::new(1.0, 1.0, -1.0),
            // Infinite reverse-z perspective keeps the near plane here.
            near: clip_from_view.w_axis.z,
            far,
            size: (size.0 as f32, size.1 as f32),
            frame,
        }
    }
}

pub struct DrawConstants {
    object_to_world: Mat4,
    world_to_object: Mat4,
    /// Unity's odd-negative-scale sign: the stages read Unity-signed tangents (`mesh::channels`).
    handedness: f32,
}

impl DrawConstants {
    pub fn new(world_from_local: Mat4) -> Self {
        Self {
            object_to_world: MIRROR * world_from_local * MIRROR,
            world_to_object: MIRROR * world_from_local.inverse() * MIRROR,
            handedness: if flipped(world_from_local) { -1.0 } else { 1.0 },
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

const SH: [&str; 7] = ["SHAr", "SHAg", "SHAb", "SHBr", "SHBg", "SHBb", "SHC"];

/// RRP's `ambient_SH*` and Unity's `unity_SH*` hold the same probe.
fn sh(name: &str, f: &Frame) -> Option<Vec<[f32; 4]>> {
    let band = name.strip_prefix("ambient_").or_else(|| name.strip_prefix("unity_"))?;
    let i = SH.iter().position(|b| *b == band)?;
    Some(vec![f.sh[i].to_array()])
}

fn view_value(name: &str, v: &ViewConstants) -> Option<Vec<[f32; 4]>> {
    let (w, h) = v.size;
    let t = v.frame.seconds;
    let zx = v.far / v.near - 1.0;
    Some(match name {
        "unity_MatrixVP" => mat(v.view_proj),
        "unity_MatrixV" => mat(v.view),
        "unity_MatrixInvV" => mat(v.inv_view),
        "unity_MatrixP" | "glstate_matrix_projection" => mat(v.proj),
        "unity_CameraToWorld" => mat(v.inv_view * MIRROR),
        "unity_WorldToCamera" => mat(MIRROR * v.view),
        "_WorldSpaceCameraPos" | "_ActualWorldSpaceCameraPos" => vec![v.camera.extend(1.0).to_array()],
        "_ProjectionParams" => vec![[1.0, v.near, v.far, 1.0 / v.far]],
        "_ZBufferParams" => vec![[zx, 1.0, zx / v.far, 1.0 / v.far]],
        "_ScreenParams" => vec![[w, h, 1.0 + 1.0 / w, 1.0 + 1.0 / h]],
        "_Time" => vec![[t / 20.0, t, t * 2.0, t * 3.0]],
        "_SinTime" => vec![[(t / 8.0).sin(), (t / 4.0).sin(), (t / 2.0).sin(), t.sin()]],
        "_CosTime" => vec![[(t / 8.0).cos(), (t / 4.0).cos(), (t / 2.0).cos(), t.cos()]],
        "_WorldSpaceLightPos0" => vec![v.frame.light_dir.extend(0.0).to_array()],
        "unity_OrthoParams" => vec![ortho_params(v.size)],
        _ => return sh(name, &v.frame),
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

/// `unity_OrthoParams` of a perspective camera whose `orthographicSize` is 1, as the client's is
/// in every capture: (size x aspect, size, 0, 0 = perspective).
pub fn ortho_params((w, h): (f32, f32)) -> [f32; 4] {
    [w / h, 1.0, 0.0, 0.0]
}

/// RRP's scene-fog globals: zero in every draw of every vanilla capture that reads them (the
/// client fogs through `_HasVFog`'s volume instead). docs/client/MATERIALS-XLATE.md § Forward.
pub const SCENE_FOG_OFF: &[&str] = &[
    "_SceneFogMode",
    "_SceneFogColor",
    "_SceneFogParams",
    "_CameraWS",
    "_DistanceParams",
    "_HeightParams",
    "_VolumeAttenuationDecay",
    "_VolumeWorldToLocal",
];

/// Constants that are the same for every view and draw.
pub fn fixed_value(name: &str) -> Option<Vec<[f32; 4]>> {
    if SCENE_FOG_OFF.contains(&name) {
        return Some(vec![[0.0; 4]]);
    }
    Some(match name {
        // The ambient probe's intensity (RRP's indirect lighting pass); the probe we feed already
        // carries TOD's ambient multiplier.
        "global_MainLightingAtten" => vec![[1.0, 0.0, 0.0, 0.0]],
        "unity_SpecCube0_HDR" | "unity_SpecCube1_HDR" => vec![[1.0, 1.0, 0.0, 0.0]],
        "unity_RenderingLayer" => vec![[f32::from_bits(1), 0.0, 0.0, 0.0]],
        // Our lighting pass adds indirect light in every deferred view, probe faces included.
        "global_DeferredIndirectLightingActive" => vec![[1.0, 0.0, 0.0, 0.0]],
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
    far: 2.0,
    size: (1.0, 1.0),
    frame: Frame::DARK,
};

/// Whether `name` changes per view or per draw; None = neither.
pub fn kind(name: &str) -> Option<Kind> {
    if view_value(name, &PROBE_VIEW).is_some() {
        return Some(Kind::View);
    }
    let draw = DrawConstants::new(Mat4::IDENTITY);
    draw_value(name, &draw).map(|_| Kind::Draw)
}

/// Whether a translated pass reading the built-in `name` gets a value.
pub fn fed(name: &str) -> bool {
    kind(name).is_some() || fixed_value(name).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bevy's infinite reverse-z perspective, near 0.1.
    const CLIP: Mat4 = Mat4::from_cols(
        Vec4::new(1.2, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 1.8, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 0.0, -1.0),
        Vec4::new(0.0, 0.0, 0.1, 0.0),
    );

    #[test]
    fn matrices_are_unity_s_own() {
        // Bevy's (0, 0, 1) is Unity's (0, 0, -1), which lands where Unity has it.
        let world = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0));
        let d = DrawConstants::new(world);
        let p = d.object_to_world * Vec4::new(0.0, 0.0, -1.0, 1.0);
        assert_eq!(p, Vec4::new(1.0, 2.0, -4.0, 1.0));
        assert_eq!(d.world_to_object * p, Vec4::new(0.0, 0.0, -1.0, 1.0));
        // And unity_MatrixVP takes it to where Bevy's own view-projection puts the Bevy point.
        let v = ViewConstants::new(CLIP, Mat4::IDENTITY, CLIP, (64, 64), 100.0, Frame::DARK);
        assert!((v.view_proj * p - CLIP * Vec4::new(1.0, 2.0, 4.0, 1.0)).length() < 1e-5);
        assert!((v.near - 0.1).abs() < 1e-6);
    }

    #[test]
    fn depth_parameters_follow_the_view_s_far_plane() {
        let v = ViewConstants::new(CLIP, Mat4::IDENTITY, CLIP, (64, 64), 100.0, Frame::DARK);
        let d = DrawConstants::new(Mat4::IDENTITY);
        assert_eq!(value("_ProjectionParams", &v, &d), Some(vec![[1.0, 0.1, 100.0, 0.01]]));
        // Unity's reversed-z `_ZBufferParams`: Linear01Depth(1) = near / far, Linear01Depth(0) = 1.
        let z = value("_ZBufferParams", &v, &d).map(|z| z[0]).unwrap_or_default();
        assert!((1.0 / (z[0] + z[1]) - 0.001).abs() < 1e-6 && z[1] == 1.0);
    }

    #[test]
    fn the_probe_answers_to_both_names() {
        let mut frame = Frame::DARK;
        frame.sh[2] = Vec4::new(0.0, 0.0, 0.0, 0.5);
        frame.light_dir = Vec3::new(0.0, 0.6, 0.8);
        let v = ViewConstants::new(CLIP, Mat4::IDENTITY, CLIP, (64, 64), 100.0, frame);
        let d = DrawConstants::new(Mat4::IDENTITY);
        assert_eq!(value("ambient_SHAb", &v, &d), Some(vec![[0.0, 0.0, 0.0, 0.5]]));
        assert_eq!(value("unity_SHAb", &v, &d), value("ambient_SHAb", &v, &d));
        assert_eq!(value("_WorldSpaceLightPos0", &v, &d), Some(vec![[0.0, 0.6, 0.8, 0.0]]));
        assert_eq!(kind("ambient_SHC"), Some(Kind::View));
    }

    #[test]
    fn handedness_follows_the_determinant() {
        assert_eq!(DrawConstants::new(Mat4::IDENTITY).handedness, 1.0);
        let mirrored = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
        assert_eq!(DrawConstants::new(mirrored).handedness, -1.0);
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
