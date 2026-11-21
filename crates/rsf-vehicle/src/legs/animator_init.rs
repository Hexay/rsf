//! `LegsAnimator` startup: `Start` / `IEStart` / `OnEnable` and `Initialize`, plus the setup-pose
//! store/restore `Initialize` wraps itself in.

use rsf_unity::mathf;

use super::animator::{HipsId, LegsAnimator};
use super::config::{BonePose, ReferencePose, ScaleReferenceMode};
use super::skeleton::Bone;
use super::{LegsEnv, Vec3, q_to_local, q_to_world};

impl LegsAnimator {
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Start()
    pub fn start(&mut self, env: &mut dyn LegsEnv) {
        self.started = true;
        self.allow_update = false;
        if !self.cfg.flags.delayed_initialization {
            self.initialize(env);
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.IEStart()
    /// The coroutine's body after its two `yield return null` frames; the caller runs it then.
    pub fn ie_start_resume(&mut self, env: &mut dyn LegsEnv) {
        if !self.has_rigidbody {
            self.has_rigidbody = env.body_velocity().is_some();
        }
        self.initialize(env);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.OnEnable()
    pub fn on_enable(&mut self, env: &mut dyn LegsEnv) {
        self.enabled = true;
        if self.started {
            if !self.legs_initialized {
                self.initialize(env);
            } else {
                self.was_instant_triggered = false;
            }
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.OnDisable()
    pub fn on_disable(&mut self) {
        self.enabled = false;
        self.legs_was_disabled = true;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Initialize()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.IK_Initialize()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.CheckIfSomeOfTheLegsHasNullBone()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Legs_RefreshLegsOwner()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Controll_DefineHashes()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.InitializeGetStepInfoReceiver()
    /// No-ops here: `Config::parse` rejects a leg with a missing bone, legs own no `Owner` pointer,
    /// `Mecanim` and `StepInfoReceiver` are null on the horse.
    pub fn initialize(&mut self, env: &mut dyn LegsEnv) {
        if self.legs_initialized {
            return;
        }
        let mut reference = None;
        if self.reference_pose_is_set(&self.cfg.setup_pose) {
            let mut r = ReferencePose::default();
            self.store_setup_pose(&mut r);
            reference = Some(r);
            let setup = self.cfg.setup_pose.clone();
            self.restore_setup_pose(&setup);
        }
        self.grounded_time = 0.0;
        self.moving_time = 0.0;
        self.is_moving_blend = 0.0;
        self.is_grounded_blend = 1.0;
        self.ragdolled_disabler_blend = 1.0;
        self.main_blend_no_ragdolling = 1.0;
        self.delta_time = 0.05;
        self.using_custom_desired_movement_direction = false;
        self.ragdolled_time = -100.0;
        self.do_back_compatibility_checks();
        self.initialize_base_transform();
        self.refresh_matrices(env);
        self.was_instant_triggered = true;
        self.user_refresh_helper_variables_on_parameters_change();
        self.initialize_stability();
        let s = self.scale_reference();
        self.final_scale_reference_sqrt = s * s;
        let (hips, base) = (self.cfg.hips, self.base());
        self.hips_initialize(HipsId::Setup, hips, base);
        self.last_applied_hips_final_position = self.sk.position(hips);
        self.hips_hubs_init();
        for i in 0..self.legs.len() {
            self.leg_init_basics(i);
        }
        for i in 0..self.legs.len() {
            self.leg_ik_initialize(i);
        }
        self.legs_initialized = true;
        self.allow_update = true;
        self.initialize_modules();
        self.prepare_values(env.delta_time());
        self.user_update_parameters_after_manual_change();
        self.user_refresh_helper_variables_on_parameters_change();
        if let Some(r) = reference {
            self.restore_setup_pose(&r);
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.DoBackCompatibilityChecks()
    fn do_back_compatibility_checks(&mut self) {
        // `ZeroStepsOnNoRaycast` is false on the horse.
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Initialize_BaseTransform()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.MotionInfluence_Init()
    fn initialize_base_transform(&mut self) {
        let base = self.base();
        self.initial_base_scale = self.sk.lossy_scale(base);
        if self.initial_base_scale.y == 0.0 {
            self.initial_base_scale = Vec3::ONE;
        }
        self.user_refresh_helper_variables_on_parameters_change();
        let mut m = self.motion;
        m.init(&self.sk, base);
        self.motion = m;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.User_RefreshHelperVariablesOnParametersChange()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.IsSetupValid() — bones always resolve (parse).
    pub fn user_refresh_helper_variables_on_parameters_change(&mut self) {
        if self.legs.is_empty() {
            return;
        }
        let lossy_x = self.sk.lossy_scale(self.base()).x;
        let leg_ref = || (f64::from(self.leg_limb_length(0)) / f64::from(mathf::max(0.001, lossy_x))) as f32;
        self.final_scale_reference = match self.cfg.scale_reference_mode {
            ScaleReferenceMode::PelvisToGroundDistance => self.hips_to_ground_distance_local(),
            ScaleReferenceMode::FirstLegLength => leg_ref(),
            ScaleReferenceMode::Custom => {
                if self.cfg.f.custom_scale_reference_value < 0.0 {
                    self.cfg.f.custom_scale_reference_value = 0.2;
                }
                self.cfg.f.custom_scale_reference_value
            }
            ScaleReferenceMode::PelvisLegAverage => {
                let p = f64::from(self.hips_to_ground_distance_local());
                (p + (f64::from(leg_ref()) - p) * 0.5) as f32
            }
        };
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.InitializeModules()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.LegsAnimatorCustomModuleHelper.PreparePlaymodeModule(LegsAnimator)
    /// port: FIMSpace.FProceduralAnimation.LegsAnimatorControlModuleBase.Base_Init(LegsAnimator,LegsAnimatorCustomModuleHelper)
    fn initialize_modules(&mut self) {
        // TODO(exact): LegsAnimatorCustomModuleHelper.PreparePlaymodeModule / module OnInit
        // (LAM_RotationStability; every Modules_* gate returns while DisableCustomModules).
        self.using_control_modules = self.cfg.modules.iter().any(|(_, name)| !name.is_empty());
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.User_UpdateParametersAfterManualChange()
    pub fn user_update_parameters_after_manual_change(&mut self) {
        if !self.allow_update {
            return;
        }
        self.modules_update_after_manual_changes();
        for i in 0..self.legs.len() {
            self.leg_update_params(i);
        }
        // `Event_OnStep` has no persistent calls and `StepInfoReceiver` is null on the horse.
        self.use_events = false;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.OnLegsReactivate()
    pub fn on_legs_reactivate(&mut self, env: &dyn LegsEnv) {
        self.refresh_matrices(env);
        let mut m = self.motion;
        m.reset(&self.sk);
        self.motion = m;
        self.modules_on_reinitialize();
        self.hips_setup.muscle.override_procedural_position(Vec3::ZERO);
        self.hips_setup.rot_muscle.override_procedural_rotation(super::Quat::IDENTITY);
        self.last_applied_hips_stability_offset = Vec3::ZERO;
        self.last_applied_hips_final_position = self.sk.position(self.cfg.hips);
        self.hips_stability_local_offset = Vec3::ZERO;
        self.hips_final_stability_offset = Vec3::ZERO;
        self.hips_reset(HipsId::Setup);
        self.glue_mode_executed = super::config::GlueMode::Moving;
        for i in 0..self.legs.len() {
            self.leg_reset(i);
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.ReferencePose.IsSet(LegsAnimator)
    fn reference_pose_is_set(&self, r: &ReferencePose) -> bool {
        r.main_hips.and_then(|p| p.source).is_some() && r.hips.len() == self.cfg.extra_hips_hubs.len() && r.legs.len() == self.legs.len()
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.StoreSetupPose(ReferencePose)
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.ReferencePose.TweakListsFor(LegsAnimator)
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.ReferencePose.LegPoseReference.SaveLegPose(Leg,LegsAnimator)
    fn store_setup_pose(&self, r: &mut ReferencePose) {
        r.hips.resize(self.cfg.extra_hips_hubs.len(), BonePose::default());
        r.legs.resize(self.legs.len(), [BonePose::default(); 4]);
        let mut main = r.main_hips.unwrap_or_default();
        self.save_pose(&mut main, Some(self.cfg.hips));
        r.main_hips = Some(main);
        for (p, &hub) in r.hips.iter_mut().zip(&self.cfg.extra_hips_hubs) {
            self.save_pose(p, Some(hub));
        }
        for (l, leg) in r.legs.iter_mut().zip(&self.legs) {
            let c = &leg.cfg;
            for (p, bone) in l.iter_mut().zip([Some(c.bone_start), Some(c.bone_mid), Some(c.bone_end), None]) {
                self.save_pose(p, bone);
            }
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.ReferencePose.BonePoseReference.SavePose(Transform,LegsAnimator)
    fn save_pose(&self, p: &mut BonePose, bone: Option<Bone>) {
        let Some(b) = bone else { return };
        let base = self.base();
        p.source = Some(b);
        p.position_in_root = self.sk.inverse_transform_point(base, self.sk.position(b));
        p.rotation_in_root = q_to_local(self.sk.rotation(base), self.sk.rotation(b));
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.RestoreSetupPose(ReferencePose)
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.ReferencePose.LegPoseReference.RestoreLegPose(LegsAnimator)
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.ReferencePose.BonePoseReference.RestorePose(LegsAnimator)
    fn restore_setup_pose(&mut self, r: &ReferencePose) {
        let poses = r.main_hips.iter().chain(&r.hips).chain(r.legs.iter().flatten());
        for p in poses {
            let Some(b) = p.source else { continue };
            let base = self.base();
            let pos = self.sk.transform_point(base, p.position_in_root);
            self.sk.set_position(b, pos);
            let rot = q_to_world(self.sk.rotation(base), p.rotation_in_root);
            self.sk.set_rotation(b, rot);
        }
    }
}
