//! `FimpIK_Limb.IKBone` (+ `FIK_IKBoneBase`) and the limb's hint mode.

use rsf_unity::unity::{self as u, native};

use super::skeleton::{Bone, Skeleton};
use super::{Quat, Vec3};

/// `FimpIK_Limb.FIK_HintMode`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HintMode {
    #[default]
    Default,
    MiddleForward,
    MiddleBack,
    OnGoal,
    EndForward,
    Leg,
    UnityHumanoidIK,
}

/// `FimpIK_Limb.IKBone`
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IkBone {
    pub bone: Bone,
    pub sqr_magn: f32,
    pub bone_length: f32,
    pub initial_local_position: Vec3,
    pub initial_local_rotation: Quat,
    pub last_key_local_rotation: Quat,
    target_to_local_space: Quat,
    default_local_pole_normal: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
    pub src_position: Vec3,
    pub src_rotation: Quat,
}

impl IkBone {
    /// `FIK_IKBoneBase(Transform)`
    pub fn new(sk: &Skeleton, bone: Bone) -> Self {
        Self {
            bone,
            sqr_magn: 0.1,
            bone_length: 0.1,
            initial_local_position: sk.local_position(bone),
            initial_local_rotation: sk.local_rotation(bone),
            last_key_local_rotation: sk.local_rotation(bone),
            target_to_local_space: Quat::default(),
            default_local_pole_normal: Vec3::ZERO,
            right: Vec3::ZERO,
            up: Vec3::ZERO,
            forward: Vec3::ZERO,
            src_position: Vec3::ZERO,
            src_rotation: Quat::default(),
        }
    }

    /// port: FIMSpace.FTools.FIK_IKBoneBase.SetChild(FIK_IKBoneBase) — `BoneLength` is the squared
    /// length too (vanilla).
    pub fn set_child(&mut self, sk: &Skeleton, child: Bone) {
        let d = sk.position(child) - sk.position(self.bone);
        self.sqr_magn = u::sqr_magnitude(d);
        self.bone_length = u::sqr_magnitude(d);
    }

    /// port: FIMSpace.FTools.FimpIK_Limb.IKBone.Init(Transform,Vector3,Vector3)
    pub fn init(&mut self, sk: &Skeleton, root: Bone, child_position: Vec3, orientation_normal: Vec3) {
        self.refresh_orientations(sk, child_position, orientation_normal);
        self.sqr_magn = u::sqr_magnitude(child_position - sk.position(self.bone));
        self.last_key_local_rotation = sk.local_rotation(self.bone);
        self.right = sk.inverse_transform_direction(self.bone, sk.right(root));
        self.up = sk.inverse_transform_direction(self.bone, sk.up(root));
        self.forward = sk.inverse_transform_direction(self.bone, sk.forward(root));
        self.capture_source_animation(sk);
    }

    /// port: FIMSpace.FTools.FimpIK_Limb.IKBone.RefreshOrientations(Vector3,Vector3)
    pub fn refresh_orientations(&mut self, sk: &Skeleton, child_position: Vec3, orientation_normal: Vec3) {
        if u::eq_v(orientation_normal, Vec3::ZERO) {
            return;
        }
        let v = u::normalized_v(child_position - sk.position(self.bone));
        if u::eq_v(v, Vec3::ZERO) {
            return;
        }
        let rotation = native::look_rotation(v, orientation_normal);
        let own = sk.rotation(self.bone);
        self.target_to_local_space = native::inverse(u::mul(native::inverse(own), rotation));
        self.default_local_pole_normal = u::rotate(native::inverse(own), orientation_normal);
    }

    /// port: FIMSpace.FTools.FimpIK_Limb.IKBone.CaptureSourceAnimation()
    pub fn capture_source_animation(&mut self, sk: &Skeleton) {
        self.src_position = sk.position(self.bone);
        self.src_rotation = sk.rotation(self.bone);
    }

    /// `IKBone.GetRotation(direction, orientationNormal)`
    pub fn get_rotation(&self, direction: Vec3, orientation_normal: Vec3) -> Quat {
        u::mul(native::look_rotation(direction, orientation_normal), self.target_to_local_space)
    }

    /// port: FIMSpace.FTools.FimpIK_Limb.IKBone.GetCurrentOrientationNormal()
    pub fn current_orientation_normal(&self, sk: &Skeleton) -> Vec3 {
        u::rotate(sk.rotation(self.bone), self.default_local_pole_normal)
    }
}
