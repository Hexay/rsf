//! `FimpIK_Limb` flex normal (the knee hint) and the solver's orientation direction.

use rsf_unity::mathf;
use rsf_unity::unity::{self as u, native};

use super::ik_bone::HintMode;
use super::ik_limb::IkLimb;
use super::skeleton::Skeleton;
use super::{LegsEnv, Vec3, div, v3};

impl IkLimb {
    /// port: FIMSpace.FTools.FimpIK_Limb.GetDefaultFlexNormal()
    pub(super) fn default_flex_normal(&self, sk: &Skeleton, env: &dyn LegsEnv) -> Vec3 {
        if self.manual_hint_position_weight > 0.0 {
            let manual = self.calculate_elbow_normal_to_position(sk, self.ik_manual_hint_position);
            if self.manual_hint_position_weight >= 1.0 {
                return manual;
            }
            return env.u_lerp_unclamped_v(u::normalized_v(self.automatic_flex_normal(sk, env)), manual, self.manual_hint_position_weight);
        }
        self.automatic_flex_normal(sk, env)
    }

    /// `FimpIK_Limb.CalculateElbowNormalToPosition(Vector3)`
    pub(super) fn calculate_elbow_normal_to_position(&self, sk: &Skeleton, target: Vec3) -> Vec3 {
        let s = self.pos(sk, 0);
        u::cross_v(target - s, self.pos(sk, 2) - s)
    }

    /// port: FIMSpace.FTools.FimpIK_Limb.GetOrientationDirection(Vector3,Vector3)
    pub(super) fn orientation_direction(&self, sk: &Skeleton, ik_position: Vec3, orientation_normal: Vec3) -> Vec3 {
        let w = f64::from;
        let v = ik_position - self.pos(sk, 0);
        if u::eq_v(v, Vec3::ZERO) {
            return Vec3::ZERO;
        }
        let sqr = u::sqr_magnitude(v);
        let num = w(sqr).sqrt() as f32;
        let num2 = ((w(sqr) + w(self.bones[0].sqr_magn) - w(self.bones[1].sqr_magn)) / 2.0 / w(num)) as f32;
        let y = w(mathf::clamp((w(self.bones[0].sqr_magn) - w(num2) * w(num2)) as f32, 0.0, f32::INFINITY)).sqrt() as f32;
        let upwards = u::cross_v(div(v, num), orientation_normal);
        u::rotate(native::look_rotation(v, upwards), v3(0.0, y, num2))
    }

    /// port: FIMSpace.FTools.FimpIK_Limb.GetAutomaticFlexNormal()
    fn automatic_flex_normal(&self, sk: &Skeleton, env: &dyn LegsEnv) -> Vec3 {
        let current = self.bones[0].current_orientation_normal(sk);
        let (mid, end) = (&self.bones[1], &self.bones[2]);
        match self.auto_hint_mode {
            HintMode::MiddleForward => env.u_lerp_unclamped_v(u::normalized_v(current), u::rotate(mid.src_rotation, mid.right), 0.5),
            HintMode::MiddleBack => u::rotate(mid.src_rotation, -mid.right),
            HintMode::EndForward => {
                let start = self.bones[0].src_position;
                let c = u::cross_v(mid.src_position + u::rotate(end.src_rotation, end.forward) - start, self.ik_target_position - start);
                if u::eq_v(c, Vec3::ZERO) { current } else { c }
            }
            HintMode::OnGoal => env.u_lerp_unclamped_v(current, u::rotate(self.late_end_bone_rotation, end.right), 0.5),
            HintMode::Leg => {
                let mut v = u::rotate(self.ik_target_rotation, end.forward * self.internal_rotation_weight_mul * 2.0);
                if self.has_root
                    && let Some(root) = self.root
                {
                    v = v + sk.forward(root) * 0.06;
                    let mut p = sk.inverse_transform_point(root, self.ik_target_position);
                    p.y = 0.0;
                    v = v + (sk.transform_point(root, p) - sk.position(root)) * 0.025;
                }
                let num = (f64::from(super::distance(sk.position(mid.bone), sk.position(end.bone))) * 0.1) as f32;
                let b = self.calculate_elbow_normal_to_position(sk, mid.src_position + v * num);
                env.u_lerp_unclamped_v(u::normalized_v(current), b, 0.85)
            }
            // The horse has no humanoid Animator (`HumanoidAnimator` null): vanilla falls through.
            HintMode::UnityHumanoidIK | HintMode::Default => current,
        }
    }
}
