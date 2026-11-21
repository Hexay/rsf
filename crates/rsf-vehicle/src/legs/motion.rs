//! `FIMSpace.FProceduralAnimation.MotionInfluenceProcessor`: how much of the base's own motion
//! the hips follow (the horse keeps x free: `AxisMotionInfluence` (0, 1, 1)).

use rsf_unity::unity as u;

use super::skeleton::{Bone, Skeleton};
use super::{Vec3, v3};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionInfluence {
    pub advanced: bool,
    pub axis: Vec3,
    pub axis_backwards: Vec3,
    multiply_blend: f32,
    pub extra_boost: f32,
    root: Bone,
    pub output_influence_offset: Vec3,
    pub previous_position: Vec3,
    pub root_offset: Vec3,
    pub local_offset: Vec3,
}

impl MotionInfluence {
    pub fn new(advanced: bool, axis: Vec3, axis_backwards: Vec3, root: Bone) -> Self {
        Self {
            advanced,
            axis,
            axis_backwards,
            multiply_blend: 1.0,
            extra_boost: 1.0,
            root,
            output_influence_offset: Vec3::ZERO,
            previous_position: Vec3::ZERO,
            root_offset: Vec3::ZERO,
            local_offset: Vec3::ZERO,
        }
    }

    /// port: FIMSpace.FProceduralAnimation.MotionInfluenceProcessor.Reset()
    pub fn reset(&mut self, sk: &Skeleton) {
        self.previous_position = sk.position(self.root);
        self.local_offset = Vec3::ZERO;
        self.root_offset = Vec3::ZERO;
    }

    /// port: FIMSpace.FProceduralAnimation.MotionInfluenceProcessor.Init(Transform)
    pub fn init(&mut self, sk: &Skeleton, root: Bone) {
        self.root = root;
        self.previous_position = sk.position(root);
        self.local_offset = Vec3::ZERO;
    }

    /// port: FIMSpace.FProceduralAnimation.MotionInfluenceProcessor.Update()
    pub fn update(&mut self, sk: &Skeleton) {
        let p = sk.position(self.root);
        self.root_offset = p - self.previous_position;
        self.previous_position = p;
        self.local_offset = sk.inverse_transform_vector(self.root, self.root_offset);
        let num = (f64::from(self.multiply_blend) * f64::from(self.extra_boost)) as f32;
        if num != 1.0 {
            self.local_offset = self.local_offset * num;
        }
        self.motion_influence(sk);
    }

    /// port: FIMSpace.FProceduralAnimation.MotionInfluenceProcessor.Motion_MotionInfluence()
    fn motion_influence(&mut self, sk: &Skeleton) {
        if !self.advanced {
            if !u::eq_v(self.axis, Vec3::ONE) {
                self.output_influence_offset = sk.transform_vector(self.root, Self::scale(self.local_offset, self.axis));
            }
        } else {
            self.output_influence_offset = sk.transform_vector(self.root, Self::scale_dir(self.local_offset, self.axis, self.axis_backwards, false));
        }
    }

    /// port: FIMSpace.FProceduralAnimation.MotionInfluenceProcessor.ScaleMotionInfluence(Vector3,Vector3)
    fn scale(v: Vec3, m: Vec3) -> Vec3 {
        let k = |c: f32, m: f32| (f64::from(c) * (1.0 - f64::from(m))) as f32;
        v3(k(v.x, m.x), k(v.y, m.y), k(v.z, m.z))
    }

    /// `ScaleMotionInfluence(Vector3, Vector3, Vector3)`; `inverse`: `ScaleMotionInfluenceInverse`.
    fn scale_dir(mut v: Vec3, fwd: Vec3, back: Vec3, inverse: bool) -> Vec3 {
        let k = |c: f32, f: f32, b: f32| {
            let m = if c > 0.0 { f } else { b };
            if inverse { c * m } else { (f64::from(c) * (1.0 - f64::from(m))) as f32 }
        };
        v = v3(k(v.x, fwd.x, back.x), k(v.y, fwd.y, back.y), k(v.z, fwd.z, back.z));
        v
    }

    /// `MotionInfluenceProcessor.CalculateInversedInfluence()`
    pub fn calculate_inversed_influence(&self, sk: &Skeleton) -> Vec3 {
        if !self.advanced {
            if !u::eq_v(self.axis, Vec3::ONE) {
                let l = self.local_offset;
                return sk.transform_vector(self.root, v3(l.x * self.axis.x, l.y * self.axis.y, l.z * self.axis.z));
            }
            return self.root_offset;
        }
        sk.transform_vector(self.root, Self::scale_dir(self.local_offset, self.axis, self.axis_backwards, true))
    }
}
