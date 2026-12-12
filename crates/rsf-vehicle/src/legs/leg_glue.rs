//! `Leg` gluing: the horse has `UseGluing` off, so `GlueBlend` is 0 and `Gluing_Update` returns at
//! its blend check; only init/reset state and that early path are ported.

use rsf_unity::mathf;

use super::animator::LegsAnimator;
use super::config::GlueMode;
use super::leg::GlueAttachement;
use super::{LegsEnv, Quat, Vec3};

/// `Leg.LegTransitionAnimation`: the fields its `Reset` / `ReInitialize` write and the hips read.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LegTransition {
    pub from_last_attachement: bool,
    pub transition_progress: f32,
    pub transition_progress_last_frame: f32,
    pub base_rotation_on_step_up: Quat,
    pub during_leg_adjust_movement: bool,
    pub was_attaching: bool,
    pub attached: bool,
    pub leg_spherize_local_vector: Vec3,
    pub leg_move_distance_factor: f32,
    pub leg_adjustement_y_offset: f32,
    pub leg_adjustement_foot_angle_offset: f32,
    pub last_applied_glue_position: Vec3,
    pub last_applied_glue_rotation: Quat,
    pub previous_position_world: Vec3,
    pub previous_rotation_world: Quat,
    pub previous_position_local: Vec3,
}

impl LegTransition {
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.GlueAttachementHandler.LegTransitionAnimation.get_LastAnimationGlueMode()
    pub fn last_animation_glue_mode(&self) -> GlueMode {
        if self.from_last_attachement { GlueMode::Idle } else { GlueMode::Moving }
    }
}

/// `Leg.GlueAttachementHandler`
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GlueHandler {
    pub anim: LegTransition,
    pub glue_animation_blend: f32,
    sd_glue_animation_blend: f32,
    last_glue_position: Vec3,
    last_glue_rotation: Quat,
    pub las_glue_mode_on_attaching: GlueMode,
}

impl LegsAnimator {
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.Gluing_Init()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.GlueAttachementHandler..ctor(Leg)
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.GlueAttachementHandler.LegTransitionAnimation..ctor(GlueAttachementHandler)
    pub fn leg_gluing_init(&mut self, i: usize) {
        self.legs[i].glue = GlueHandler { las_glue_mode_on_attaching: self.glue_mode_executed, ..GlueHandler::default() };
        self.leg_transition_reset(i);
        self.leg_glue_handler_reset(i, true);
        self.leg_glue_reset(i, true);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.Glue_Reset(Boolean)
    pub fn leg_glue_reset(&mut self, i: usize, initializing: bool) {
        let end = self.legs[i].cfg.bone_end;
        let (p, r) = (self.sk.position(end), self.sk.rotation(end));
        let local = self.to_root_local(p);
        let leg = &mut self.legs[i];
        leg.g_attached = false;
        if initializing {
            leg.glue_last_attach_position = p;
            leg.glue_last_attach_rotation = r;
            leg.glue_position = p;
            leg.glue_last_attach_position_root_local = local;
            leg.g_last_pre_glue_source_local_ik_pos = leg.glue_last_attach_position;
            leg.g_pre_glue_source_local_ik_pos = leg.source_ik_pos;
            leg.a.pre_ik_pos_for_gluing = p;
            leg.g_las_grounded_pos_local = leg.glue_last_attach_position_root_local;
        }
        leg.g_attachement = GlueAttachement { pos_in_attachement_local: leg.final_ik_pos, rot_in_attachement_local: leg.final_ik_rot, ..GlueAttachement::default() };
        leg.g_refernce_swing = Vec3::ZERO;
        leg.g_was_disabled = true;
        self.leg_glue_handler_reset(i, initializing);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.GlueAttachementHandler.Reset(Boolean)
    pub fn leg_glue_handler_reset(&mut self, i: usize, initializing: bool) {
        let end = self.legs[i].cfg.bone_end;
        let (p, r) = (self.sk.position(end), self.sk.rotation(end));
        let g = &mut self.legs[i].glue;
        g.glue_animation_blend = 0.0;
        g.sd_glue_animation_blend = 0.0;
        if initializing {
            g.last_glue_position = p;
            g.last_glue_rotation = r;
        }
        self.leg_transition_reset(i);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.GlueAttachementHandler.LegTransitionAnimation.Reset()
    fn leg_transition_reset(&mut self, i: usize) {
        let base_rot = self.sk.rotation(self.base());
        let a = &mut self.legs[i].glue.anim;
        a.from_last_attachement = false;
        a.transition_progress = 0.0;
        a.transition_progress_last_frame = 0.0;
        a.base_rotation_on_step_up = base_rot;
        a.during_leg_adjust_movement = false;
        a.was_attaching = false;
        a.attached = false;
        a.leg_spherize_local_vector = Vec3::ZERO;
        self.leg_transition_reinitialize(i);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.GlueAttachementHandler.LegTransitionAnimation.ReInitialize()
    fn leg_transition_reinitialize(&mut self, i: usize) {
        let (p, r) = (self.legs[i].source_ik_pos, self.legs[i].source_ik_rot);
        let local = self.to_root_local(p);
        let a = &mut self.legs[i].glue.anim;
        a.last_applied_glue_position = p;
        a.last_applied_glue_rotation = r;
        a.previous_position_world = p;
        a.previous_rotation_world = r;
        a.previous_position_local = local;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.Gluing_Update()
    pub fn leg_gluing_update(&mut self, _env: &dyn LegsEnv, i: usize) {
        let w = f64::from;
        let mut b = (w(self.glue_blend()) * w(self.legs[i].extra_gluing_blend) * w(self.ragdolled_disabler_blend) * w(self.not_sliding_blend)) as f32;
        if self.cfg.flags.glue_only_on_idle {
            b *= 1.0 - self.is_moving_blend;
        }
        if self.grounded {
            if self.grounded_time < 0.25 {
                self.legs[i].g_just_landed = true;
                b = (w(b) * (0.1 + w(mathf::inverse_lerp_exact(0.0, 0.25, self.grounded_time)) * 0.9)) as f32;
            } else {
                self.legs[i].g_just_landed = false;
            }
        } else {
            self.legs[i].g_just_landed = false;
            b *= self.is_grounded_blend;
        }
        self.legs[i].glue_target_blend = b;
        if b < 0.0001 {
            self.legs[i].glue_target_blend = 0.0;
            self.legs[i].g_was_disabled = true;
            return;
        }
        // TODO(exact): attach/detach conditions, LegTransitionAnimation and Gluing_UpdateAttachement
        // (unreached with UseGluing off).
        if self.legs[i].g_was_disabled {
            self.leg_glue_reset(i, false);
            self.legs[i].g_was_disabled = false;
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.Gluing_ApplyCoords()
    pub fn leg_gluing_apply_coords(&mut self, i: usize) {
        let animate_feet = self.cfg.flags.animate_feet;
        let leg = &mut self.legs[i];
        if leg.glue_target_blend < 0.0001 {
            return;
        }
        let num = leg.glue_target_blend * leg.glue.glue_animation_blend;
        let target = leg.glue_position + leg.g_glue_drag_offset;
        if num >= 1.0 {
            leg.final_ik_pos = target;
            if animate_feet {
                leg.final_ik_rot = leg.glue_rotation;
            }
        } else {
            leg.final_ik_pos = rsf_unity::unity::lerp_unclamped_v(leg.a.pre_ik_pos_for_gluing, target, num);
            if animate_feet {
                leg.final_ik_rot = rsf_unity::unity::lerp_unclamped(leg.final_ik_rot, leg.glue_rotation, num);
            }
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.Control_StepEventCalcs()
    pub fn leg_control_step_event_calcs(&mut self, env: &dyn LegsEnv, i: usize) {
        self.leg_step_event_restore(env, i);
        if self.cfg.flags.use_gluing && !self.legs[i].step_sent {
            // TODO(exact): the gluing step confirmation (unreached with UseGluing off).
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.StepEventRestore()
    fn leg_step_event_restore(&mut self, env: &dyn LegsEnv, i: usize) {
        let leg = &self.legs[i];
        let blocked = !self.use_events || !leg.step_sent || env.unscaled_time() - leg.step_sent_at < 0.1 || self.grounded_time < 0.1;
        if !blocked {
            // TODO(exact): the restore conditions past UseEvents (false on the horse: no OnStep listener).
        }
    }
}
