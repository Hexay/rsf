//! `LegsAnimator` state blends (grounded / moving / sliding / ragdoll), activation, the user
//! setters RidableHorse drives, and the custom-module gates (all closed: `DisableCustomModules`).

use rsf_unity::mathf;
use rsf_unity::unity as u;

use super::animator::LegsAnimator;
use super::config::GlueMode;
use super::{LegsEnv, Vec3};

impl LegsAnimator {
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.CheckActivation()
    pub fn check_activation(&mut self, env: &dyn LegsEnv) {
        if self.cfg.f.fade_off_at_distance < 0.01 {
            self.culling_blend = 1.0;
        } else if self.culling_blend < 1.0 {
            // TODO(exact): the Camera.main distance fade (no camera on a server; FadeOffAtDistance is 0).
            self.culling_blend = 1.0;
        }
        if self.legs_was_disabled && self.main_blend_no_ragdolling > 0.0 && self.legs_initialized {
            self.on_legs_reactivate(env);
            self.legs_was_disabled = false;
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Controll_Update()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.UpdateBeingRagdolled()
    pub fn controll_update(&mut self) {
        let dt = self.delta_time;
        let w = f64::from;
        if self.ragdolled {
            if self.ragdolled_time < 0.0 {
                self.ragdolled_time = 0.0;
            }
            self.ragdolled_time += dt;
            self.ragdolled_disabler_blend = mathf::move_towards(self.ragdolled_disabler_blend, 0.0, (w(dt) * 6.0) as f32);
            self.update_being_ragdolled();
        } else {
            if self.ragdolled_time > 0.0 {
                self.ragdolled_time = 0.0;
            }
            self.ragdolled_time -= dt;
            let min = self.min_non_ragdolled_for_blend_out;
            let flag = !(min > 0.0) || 0.0 - self.ragdolled_time > min;
            if flag {
                let before = self.ragdolled_disabler_blend;
                self.ragdolled_disabler_blend = mathf::move_towards(before, 1.0, (w(dt) * 4.0) as f32);
                if before != self.ragdolled_disabler_blend {
                    self.update_being_ragdolled();
                }
            } else {
                self.ragdolled_disabler_blend = mathf::move_towards(self.ragdolled_disabler_blend, 0.0, (w(dt) * 6.0) as f32);
            }
        }
        self.helper_was_moving = self.moving || self.is_moving_blend > 0.5;
        // `Mecanim` is null on the server horse: every `_hash_*` stays -1.
        self.glue_mode_executed = match self.cfg.glue_mode {
            GlueMode::Automatic if self.grounded_time < 0.1 || self.moving => GlueMode::Moving,
            GlueMode::Automatic => GlueMode::Idle,
            m => m,
        };
        if self.grounded && self.grounded_time < 0.2 {
            self.glue_mode_executed = GlueMode::Moving;
        }
        self.grounded_time = Self::signed_timer(self.grounded_time, self.grounded, dt);
        self.moving_time = Self::signed_timer(self.moving_time, self.moving, dt);
        let f = self.cfg.f;
        let lerp = |a: f32, b: f32, t: f32| (w(a) + (w(b) - w(a)) * w(t)) as f32;
        self.glueing_floor_level =
            if self.cfg.flags.gluing_floor_level_use_on_moving { lerp(f.gluing_floor_level, f.gluing_floor_level_on_moving, self.is_moving_blend) } else { f.gluing_floor_level };
        self.step_points_overlap_radius = if self.cfg.flags.use_step_points_overlap_radius_on_moving {
            lerp(f.step_points_overlap_radius, f.step_points_overlap_radius_on_moving, self.is_moving_blend)
        } else {
            f.step_points_overlap_radius
        };
    }

    /// `GroundedTime` / `MovingTime`: counts up while `on`, down (negative) while off.
    fn signed_timer(t: f32, on: bool, dt: f32) -> f32 {
        if on { (if t < 0.0 { 0.0 } else { t }) + dt } else { (if t > 0.0 { 0.0 } else { t }) - dt }
    }

    fn update_being_ragdolled(&mut self) {
        for i in 0..self.legs.len() {
            self.leg_update_params(i);
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.UpdateGroundedBlend()
    pub fn update_grounded_blend(&mut self, env: &dyn LegsEnv) {
        let w = f64::from;
        let (speed, dt) = (self.cfg.f.unground_fade_speed, self.delta_time);
        if self.grounded {
            self.is_grounded_blend = if speed >= 1.0 { 1.0 } else { mathf::move_towards(self.is_grounded_blend, 1.0, (w(dt) * w(env.u_lerp_unclamped(20.0, 60.0, speed))) as f32) };
            return;
        }
        if speed >= 1.0 {
            self.is_grounded_blend = 0.0;
            return;
        }
        let t = (w(dt) * w(env.u_lerp_unclamped(6.0, 20.0, speed))) as f32;
        self.is_grounded_blend = mathf::lerp_exact(self.is_grounded_blend, -0.01, t);
        if self.is_grounded_blend < 0.0 {
            self.is_grounded_blend = 0.0;
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.UpdateMovingBlend()
    pub fn update_moving_blend(&mut self, env: &dyn LegsEnv) {
        let (speed, dt) = (self.cfg.f.is_moving_fade_speed, self.delta_time);
        let target = if self.moving { 1.0 } else { 0.0 };
        self.is_moving_blend = if speed >= 1.0 {
            target
        } else {
            let step = (f64::from(dt) * f64::from(env.u_lerp_unclamped(5.0, 60.0, speed))) as f32;
            mathf::move_towards(self.is_moving_blend, target, step)
        };
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.UpdateSlidingBlend()
    pub fn update_sliding_blend(&mut self) {
        let target = if self.sliding { 0.0 } else { 1.0 };
        self.not_sliding_blend = mathf::move_towards(self.not_sliding_blend, target, (f64::from(self.delta_time) * 6.0) as f32);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.ExtraControls_Update()
    pub fn extra_controls_update(&mut self) {
        self.just_grounded = self.grounded && self.grounded_time < 0.2;
        if self.cfg.f.repose_gluing_after > 0.0 {
            // TODO(exact): IK_TriggerReglue (ReposeGluingAfter is 0 on the horse).
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.RefreshTargetMovementDirectionHelper()
    pub fn refresh_target_movement_direction_helper(&mut self, env: &mut dyn LegsEnv) {
        if self.using_custom_desired_movement_direction {
            return;
        }
        if !self.moving {
            self.desired_movement_direction = Vec3::ZERO;
        } else if self.has_rigidbody
            && let Some(v) = env.body_velocity()
        {
            let small = f64::from(u::magnitude(v)) < f64::from(self.scale_reference()) * 0.1;
            self.desired_movement_direction = if small { Vec3::ZERO } else { u::normalized_v(v) };
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.User_SetIsGrounded(Boolean)
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Control_OnLand()
    pub fn user_set_is_grounded(&mut self, grounded: bool) {
        // `Control_OnLand` returns while `StepEventOnLanding` is off; `Control_OnLooseGround` is empty.
        self.grounded = grounded;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.User_SetIsMoving(Boolean)
    pub fn user_set_is_moving(&mut self, moving: bool) {
        self.moving = moving;
    }

    fn modules_dispatch(&self) {
        if self.using_control_modules && !self.cfg.flags.disable_custom_modules {
            // TODO(exact): LegsAnimatorControlModuleBase callbacks (DisableCustomModules on the horse).
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Modules_OnReInitialize()
    pub fn modules_on_reinitialize(&mut self) {
        self.modules_dispatch();
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Modules_UpdateAfterManualChanges()
    pub fn modules_update_after_manual_changes(&mut self) {
        self.modules_dispatch();
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Modules_Update()
    pub fn modules_update(&mut self) {
        self.modules_dispatch();
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Modules_AfterAnimatorCaptureUpdate()
    pub fn modules_after_animator_capture_update(&mut self) {
        self.modules_dispatch();
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Modules_PreLateUpdate()
    pub fn modules_pre_late_update(&mut self) {
        self.modules_dispatch();
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Modules_LateUpdatePreApply()
    pub fn modules_late_update_pre_apply(&mut self) {
        self.modules_dispatch();
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Modules_PostLateUpdate()
    pub fn modules_post_late_update(&mut self) {
        self.modules_dispatch();
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Modules_LegBeforeRaycastingUpdate(Leg)
    pub fn modules_leg_before_raycasting_update(&mut self, _i: usize) {
        self.modules_dispatch();
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Modules_Leg_LateUpdate(Leg)
    pub fn modules_leg_late_update(&mut self, _i: usize) {
        self.modules_dispatch();
    }
}
