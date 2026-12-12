//! `Leg` ground raycasts: the horse casts `StraightDown` with a `Linecast` from hips height
//! (`ERaycastStartHeight.Hips`) and `Detach`es on a miss.

use rsf_unity::mathf;
use rsf_unity::unity::{self as u, native};

use super::animator::LegsAnimator;
use super::config::{NoRaycastBehaviour, RaycastStartHeight, RaycastStyle};
use super::{LegsEnv, Quat, Vec3};

impl LegsAnimator {
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.Raycasting_Init()
    pub fn leg_raycasting_init(&mut self, i: usize) {
        self.legs[i].ankle_aligned_on_ground_hit_world_pos = self.sk.position(self.legs[i].cfg.bone_end);
        self.legs[i].raycast_slope_angle = 0.0;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.Raycasting_PreLateUpdate()
    pub fn leg_raycasting_pre_late_update(&mut self, env: &mut dyn LegsEnv, i: usize) {
        self.legs[i].raycast_hitted = false;
        self.legs[i].no_raycast_skip_feet_calcs = false;
        if !self.legs[i].disable_source_raycast {
            if self.cfg.raycast_style == RaycastStyle::NoRaycasting {
                // TODO(exact): GenerateZeroFloorRaycastHit / CustomRaycastValidate (the horse raycasts).
                self.legs[i].no_raycast_skip_feet_calcs = true;
                self.legs[i].using_empty_raycast = true;
                self.legs[i].ankle_aligned_on_ground_hit_rotation = self.legs[i].source_ik_rot;
            } else {
                self.legs[i].using_empty_raycast = false;
                match self.cfg.raycast_style {
                    RaycastStyle::StraightDown => self.leg_raycast_straight_down(env, i),
                    // TODO(exact): Raycast_OriginToFoot / Raycast_AlongBones (the horse casts StraightDown).
                    _ => self.leg_raycast_straight_down(env, i),
                }
                if !self.legs[i].raycast_hitted {
                    self.leg_no_raycast_behaviour(i);
                }
            }
            self.legs[i].user_raycast_hitted_source = self.legs[i].raycast_hitted;
            self.leg_custom_raycast_on_blend_out(i);
        }
        if self.legs[i].using_custom_raycast {
            let hit = self.legs[i].custom_raycast_hit;
            self.legs[i].raycast_hitted = true;
            self.legs[i].leg_ground_hit = hit;
            self.legs[i].ground_hit_root_space_pos = self.to_root_local(hit.point);
            self.legs[i].using_empty_raycast = true;
            self.legs[i].no_raycast_skip_feet_calcs = true;
            self.leg_raycasting_calculate_basis(i);
            self.legs[i].ankle_aligned_on_ground_hit_rotation = self.leg_aligned_on_ground_hit_rot(i, self.legs[i].source_ik_rot, hit.normal);
        }
        if !self.legs[i].no_raycast_skip_feet_calcs {
            let leg = &self.legs[i];
            let r = if leg.raycast_hitted { self.leg_aligned_on_ground_hit_rot(i, leg.source_ik_rot, leg.leg_ground_hit.normal) } else { leg.source_ik_rot };
            let leg = &mut self.legs[i];
            if leg.raycast_hitted {
                leg.last_ground_hit_with_target = leg.leg_ground_hit;
            }
            leg.ankle_aligned_on_ground_hit_rotation = r;
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.NoRaycastBehaviour()
    fn leg_no_raycast_behaviour(&mut self, _i: usize) {
        if self.cfg.no_raycast != NoRaycastBehaviour::Detach {
            // TODO(exact): ZeroFloorSteps / KeepAttached (the horse Detaches).
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg._CustomRaycastOnBlendOut()
    fn leg_custom_raycast_on_blend_out(&mut self, i: usize) {
        let dt = self.delta_time;
        let leg = &mut self.legs[i];
        if leg.using_custom_raycast || leg.custom_raycast_blend_in <= 0.0 {
            return;
        }
        leg.custom_raycast_blend_in -= (f64::from(dt) * 8.0) as f32;
        if leg.custom_raycast_blend_in < 0.0 {
            leg.custom_raycast_blend_in = 0.0;
        }
        if !leg.raycast_hitted {
            leg.leg_ground_hit = leg.custom_raycast_hit;
            return;
        }
        let t = leg.custom_raycast_blend_in;
        let mut hit = leg.leg_ground_hit;
        hit.point = rsf_unity::unity::lerp_unclamped_v(hit.point, leg.previous_custom_raycasting_ik_pos, t);
        hit.normal = rsf_unity::unity::native_vec::slerp_unclamped_v(hit.normal, leg.custom_raycast_hit.normal, t);
        leg.leg_ground_hit = hit;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.Raycast_StraightDown()
    fn leg_raycast_straight_down(&mut self, env: &mut dyn LegsEnv, i: usize) {
        let w = f64::from;
        let key = self.legs[i].ankle_h.last_keyframe_root_pos;
        let mut origin = self.hips(self.legs[i].parent_hub).last_root_local_pos;
        let num;
        if self.cfg.raycast_start_height == RaycastStartHeight::FirstBone {
            origin = self.sk.position(self.legs[i].cfg.bone_start);
            num = self.legs[i].ik.full_length;
        } else {
            origin.x = key.x;
            origin.z = key.z;
            let ly = self.sk.lossy_scale(self.base()).y;
            num = (w(self.scale_reference()) * (w(self.cfg.f.raycast_start_height_mul) / w(ly))) as f32;
            if self.cfg.raycast_start_height == RaycastStartHeight::StaticScaleReference {
                origin.y = num;
            }
            origin = self.root_to_world(origin);
        }
        self.legs[i].last_raycasting_origin = origin;
        let down = -self.up;
        let v2 = origin + down * num;
        let num2 = (w(self.scale_reference()) * w(self.cfg.f.cast_distance)) as f32;
        let ray_end = v2 + down * num2;
        self.legs[i].last_raycasting_end_point = ray_end;
        if self.leg_do_raycasting(env, i, origin, ray_end) {
            self.leg_capture_raycast_hit(i);
        } else {
            self.legs[i].ankle_aligned_on_ground_hit_world_pos = self.legs[i].ik.bones[2].src_position;
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.DoRaycasting(Vector3,Vector3)
    pub fn leg_do_raycasting(&mut self, env: &mut dyn LegsEnv, i: usize, origin: Vec3, ray_end: Vec3) -> bool {
        let w = f64::from;
        let mask = self.cfg.ground_mask;
        let trig = self.cfg.raycast_trigger;
        let hit = if !self.cfg.spherecast {
            env.linecast(origin, ray_end, mask, trig)
        } else {
            let num = (w(self.scale_reference()) * 0.065 * w(self.cfg.f.spherecast_resize)) as f32;
            let v = ray_end - origin;
            let num2 = u::magnitude(v) - num;
            let mut hit = env.sphere_cast(origin, num, u::normalized_v(v), num2 - num, mask, trig);
            if let Some(h) = &mut hit
                && self.cfg.f.spherecast_realign > 0.0
            {
                let key = self.legs[i].ankle_h.last_keyframe_root_pos;
                let t = self.cfg.f.spherecast_realign;
                let mut local = self.to_root_local(h.point);
                local.x = rsf_unity::mathf::lerp_unclamped(local.x, key.x, t);
                local.z = rsf_unity::mathf::lerp_unclamped(local.z, key.z, t);
                h.point = self.root_to_world(local);
            }
            hit
        };
        // A miss leaves the out RaycastHit zeroed.
        self.legs[i].leg_ground_hit = hit.unwrap_or_default();
        hit.is_some()
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.CaptureRaycastHitForLeg()
    fn leg_capture_raycast_hit(&mut self, i: usize) {
        let hit = self.legs[i].leg_ground_hit;
        self.legs[i].raycast_hitted = true;
        self.legs[i].ground_hit_root_space_pos = self.to_root_local(hit.point);
        let slope = u::angle_v(self.up, hit.normal);
        self.legs[i].raycast_slope_angle = slope;
        if slope > 45.0 {
            let t = (f64::from(mathf::inverse_lerp_exact(45.0, 90.0, slope)) * 0.5) as f32;
            self.legs[i].leg_ground_hit.normal = rsf_unity::unity::native_vec::slerp_v(hit.normal, self.up, t);
        }
        self.leg_raycasting_calculate_basis(i);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg._Raycasting_CalculateBasis()
    fn leg_raycasting_calculate_basis(&mut self, i: usize) {
        let leg = &self.legs[i];
        let p = self.leg_aligned_on_ground_hit_pos(i, leg.ground_hit_root_space_pos, leg.leg_ground_hit.point, leg.leg_ground_hit.normal);
        let local = self.to_root_local(p);
        let leg = &mut self.legs[i];
        leg.previous_ankle_aligned_on_ground_hit_world_pos = leg.ankle_aligned_on_ground_hit_world_pos;
        leg.ankle_aligned_on_ground_hit_world_pos = p;
        leg.ankle_aligned_on_ground_hit_root_local = local;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.GetAlignedOnGroundHitPos(Vector3,Vector3,Vector3)
    fn leg_aligned_on_ground_hit_pos(&self, i: usize, root_space_hit: Vec3, world_hit: Vec3, normal: Vec3) -> Vec3 {
        let mut local = root_space_hit;
        local.y = self.to_root_local(world_hit + normal * self.legs[i].c_ankle_to_heel_world_height).y;
        self.root_to_world(local)
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.GetAlignedOnGroundHitRot(Quaternion,Vector3)
    fn leg_aligned_on_ground_hit_rot(&self, i: usize, source: Quat, normal: Vec3) -> Quat {
        let up = u::rotate(source, self.legs[i].ik.bones[2].up);
        u::mul(native::from_to_rotation_q(up, normal), source)
    }
}
