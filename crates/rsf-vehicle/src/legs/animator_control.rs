//! `LegsAnimator.Update` / `LateUpdate` and the stacks they run (the leg and hips writes happen in
//! `LateUpdateStack`, after the Animator wrote its pose).

use super::animator::LegsAnimator;
use super::LegsEnv;

impl LegsAnimator {
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Update()
    pub fn update(&mut self, env: &mut dyn LegsEnv) {
        if !self.enabled || !self.legs_initialized {
            return;
        }
        self.check_activation(env);
        let delta = env.delta_time();
        self.prepare_values(delta);
        if self.allow_update && !self.cfg.flags.animate_physics && !self.legs_was_disabled {
            self.update_stack(env, delta);
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.LateUpdate()
    pub fn late_update(&mut self, env: &mut dyn LegsEnv) {
        if !self.enabled || !self.allow_update || self.legs_was_disabled {
            return;
        }
        if self.cfg.flags.animate_physics {
            if !self.fixed_updated {
                return;
            }
            self.fixed_updated = false;
        }
        self.pre_late_update_stack(env);
        self.late_update_stack(env);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.PrepareValues(Single)
    pub fn prepare_values(&mut self, _delta: f32) {
        let w = f64::from;
        self.main_blend_no_ragdolling = (w(self.cfg.f.legs_animator_blend) * w(self.culling_blend) * w(self.protected_blend)) as f32;
        self.main_blend = self.main_blend_no_ragdolling * self.ragdolled_disabler_blend;
        self.main_blend_plus_grounded = self.main_blend * self.is_grounded_blend;
        if self.last_main_blend != self.main_blend {
            self.last_main_blend_changed = true;
            for i in 0..self.legs.len() {
                self.leg_ik_update_params_base(i);
            }
        } else {
            self.last_main_blend_changed = false;
        }
        self.last_main_blend = self.main_blend;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.UpdateStack(Single)
    fn update_stack(&mut self, env: &mut dyn LegsEnv, delta: f32) {
        self.delta_time = delta;
        self.scale = self.sk.lossy_scale(self.base()).y;
        if self.main_blend > 0.0 {
            if !self.was_instant_triggered {
                self.ik_trigger_glue_instant_transition();
            }
            self.refresh_target_movement_direction_helper(env);
            self.controll_update();
            self.update_grounded_blend(env);
            self.update_moving_blend(env);
            self.update_sliding_blend();
            self.hips_pre_calibrate_all();
            self.legs_pre_calibrate();
            self.extra_controls_update();
            self.modules_update();
        } else {
            self.controll_update();
            self.legs_pre_calibrate();
            self.legs_was_disabled = true;
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.PreLateUpdateStack()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.BaseObject_MotionUpdate()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Legs_CheckAnimatorPose()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Legs_BeginLateUpdate()
    fn pre_late_update_stack(&mut self, env: &mut dyn LegsEnv) {
        self.refresh_matrices(env);
        for i in 0..self.legs.len() {
            self.leg_check_animator_pose(i);
        }
        self.modules_after_animator_capture_update();
        let mut m = self.motion;
        m.update(&self.sk);
        self.motion = m;
        self.hips_pre_late_update();
        self.hips_late_update(env);
        for i in 0..self.legs.len() {
            self.leg_begin_late_update(env, i);
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.LateUpdateStack()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Legs_LateUpdate()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Legs_LateUpdate_Apply()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.LateUpdate_Apply()
    fn late_update_stack(&mut self, env: &mut dyn LegsEnv) {
        if self.main_blend > 0.001 {
            self.legs_mid_late_update_and_raycasting(env);
        }
        self.modules_pre_late_update();
        for i in 0..self.legs.len() {
            self.leg_late_update(env, i);
        }
        self.hips_post_late_update(env);
        self.modules_late_update_pre_apply();
        for i in 0..self.legs.len() {
            self.leg_ik_post_update(env, i);
        }
        self.modules_post_late_update();
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Legs_PreCalibrate()
    fn legs_pre_calibrate(&mut self) {
        for i in 0..self.legs.len() {
            self.leg_pre_calibrate(i);
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Legs_MidLateUpdateAndRaycasting()
    fn legs_mid_late_update_and_raycasting(&mut self, env: &mut dyn LegsEnv) {
        if self.cfg.flags.use_raycasts_for_is_grounded {
            // TODO(exact): raycast grounding (UseRaycastsForIsGrounded is off on the horse).
        }
        for i in 0..self.legs.len() {
            self.leg_pre_late_update(env, i);
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.IK_TriggerGlueInstantTransition()
    fn ik_trigger_glue_instant_transition(&mut self) {
        self.was_instant_triggered = true;
        for leg in &mut self.legs {
            leg.g_instant_reglue = true;
        }
    }
}
