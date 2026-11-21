//! `LegsAnimator`'s runtime state and its root-space helpers. The update stack is in
//! `animator_control`, initialization in `animator_init`, blends and modules in `animator_blends`.

use rsf_unity::mathf;

use super::config::{Calibrate, Config, GlueMode};
use super::hips::Hips;
use super::hips_impulse::{Impulse, ImpulseSums};
use super::leg::Leg;
use super::motion::MotionInfluence;
use super::muscle::Eulers;
use super::skeleton::{Bone, Skeleton};
use super::{Quat, Vec3};

/// Which `HipsReference`: `HipsSetup` or `HipsHubs[i]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HipsId {
    Setup,
    Hub(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct LegsAnimator {
    pub cfg: Config,
    pub sk: Skeleton,
    pub legs: Vec<Leg>,
    pub hips_setup: Hips,
    pub hips_hubs: Vec<Hips>,
    pub hips_hubs_using: bool,
    pub motion: MotionInfluence,
    /// `MonoBehaviour.enabled` (RidableHorse toggles it).
    pub enabled: bool,
    pub legs_initialized: bool,
    pub allow_update: bool,
    pub started: bool,
    pub fixed_updated: bool,
    pub was_instant_triggered: bool,
    pub legs_was_disabled: bool,
    /// `Rigidbody != null` once `IEStart` looked it up.
    pub has_rigidbody: bool,
    pub grounded: bool,
    pub moving: bool,
    pub sliding: bool,
    pub ragdolled: bool,
    pub not_sliding_blend: f32,
    pub is_grounded_blend: f32,
    pub is_moving_blend: f32,
    pub ragdolled_disabler_blend: f32,
    pub ragdolled_time: f32,
    pub min_non_ragdolled_for_blend_out: f32,
    pub helper_was_moving: bool,
    pub just_grounded: bool,
    pub grounded_time: f32,
    pub moving_time: f32,
    pub delta_time: f32,
    pub scale: f32,
    pub up: Vec3,
    pub main_blend: f32,
    pub main_blend_no_ragdolling: f32,
    pub main_blend_plus_grounded: f32,
    pub last_main_blend: f32,
    pub last_main_blend_changed: bool,
    pub culling_blend: f32,
    pub protected_blend: f32,
    pub desired_movement_direction: Vec3,
    pub using_custom_desired_movement_direction: bool,
    pub step_points_overlap_radius: f32,
    pub use_events: bool,
    pub glue_mode_executed: GlueMode,
    pub glueing_floor_level: f32,
    pub final_scale_reference: f32,
    pub final_scale_reference_sqrt: f32,
    pub initial_base_scale: Vec3,
    pub calc_ray_grounding: f32,
    pub calc_last_grounded: f32,
    pub repose_gluing_timer: f32,
    pub reposed_gluing: bool,
    pub dont_glue_attach_if_too_near_opposite_leg: f32,
    pub using_control_modules: bool,
    /// `_spineBoneCalibrate` / `_ChestBoneCalibrate`: the bone and its first-seen local rotation.
    pub spine_calibrate: Option<(Bone, Quat)>,
    pub chest_calibrate: Option<(Bone, Quat)>,
    pub impulses: Vec<Impulse>,
    pub imp: ImpulseSums,
    pub hips_stability_local_offset: Vec3,
    pub hips_rotation_muscle: Eulers,
    pub hips_final_stability_offset: Vec3,
    pub last_applied_hips_stability_offset: Vec3,
    pub last_applied_hips_final_position: Vec3,
    pub last_applied_hips_final_offset: Vec3,
    pub last_applied_hips_final_rotation_offset: Quat,
    pub last_hips_rotation_offset_outside_info: Quat,
    pub hips_modules_extra_w_offset: Vec3,
    pub hips_modules_extra_rot_offset: Vec3,
    pub update_hips_adjustements: bool,
}


impl LegsAnimator {
    /// The component as the prefab holds it, before `Start` (field initializers + serialized values).
    pub fn new(cfg: Config) -> Self {
        let hips_setup = Hips::new(cfg.hips, cfg.hips_elasticity_blend, cfg.hips_muscle, cfg.hips_rot_muscle);
        let motion = MotionInfluence::new(cfg.motion_advanced, cfg.motion_axis, cfg.motion_axis_back, cfg.base_transform);
        let legs = cfg.legs.iter().map(|l| Leg::new(l, &cfg.skeleton)).collect();
        Self {
            sk: cfg.skeleton.clone(),
            legs,
            hips_setup,
            hips_hubs: Vec::new(),
            hips_hubs_using: false,
            motion,
            enabled: true,
            legs_initialized: false,
            allow_update: false,
            started: false,
            fixed_updated: false,
            was_instant_triggered: true,
            legs_was_disabled: false,
            has_rigidbody: false,
            grounded: true,
            moving: false,
            sliding: false,
            ragdolled: false,
            not_sliding_blend: 1.0,
            is_grounded_blend: 0.0,
            is_moving_blend: 0.0,
            ragdolled_disabler_blend: 1.0,
            ragdolled_time: 0.0,
            min_non_ragdolled_for_blend_out: 0.0,
            helper_was_moving: false,
            just_grounded: false,
            grounded_time: 0.0,
            moving_time: 0.0,
            delta_time: 0.0,
            scale: 0.0,
            up: Vec3::UP,
            main_blend: 0.0,
            main_blend_no_ragdolling: 0.0,
            main_blend_plus_grounded: 0.0,
            last_main_blend: 1.0,
            last_main_blend_changed: false,
            culling_blend: 1.0,
            protected_blend: 1.0,
            desired_movement_direction: Vec3::ZERO,
            using_custom_desired_movement_direction: false,
            step_points_overlap_radius: 0.0,
            use_events: false,
            glue_mode_executed: GlueMode::Idle,
            glueing_floor_level: 0.0,
            final_scale_reference: 0.5,
            final_scale_reference_sqrt: 0.1,
            initial_base_scale: Vec3::ONE,
            calc_ray_grounding: 0.0,
            calc_last_grounded: -1.0,
            repose_gluing_timer: 0.0,
            reposed_gluing: false,
            dont_glue_attach_if_too_near_opposite_leg: 0.0,
            using_control_modules: false,
            spine_calibrate: None,
            chest_calibrate: None,
            impulses: Vec::new(),
            imp: ImpulseSums::default(),
            hips_stability_local_offset: Vec3::ZERO,
            hips_rotation_muscle: Eulers::default(),
            hips_final_stability_offset: Vec3::ZERO,
            last_applied_hips_stability_offset: Vec3::ZERO,
            last_applied_hips_final_position: Vec3::ZERO,
            last_applied_hips_final_offset: Vec3::ZERO,
            last_applied_hips_final_rotation_offset: Quat::IDENTITY,
            last_hips_rotation_offset_outside_info: Quat::IDENTITY,
            hips_modules_extra_w_offset: Vec3::ZERO,
            hips_modules_extra_rot_offset: Vec3::ZERO,
            update_hips_adjustements: true,
            cfg,
        }
    }

    pub fn hips(&self, h: HipsId) -> &Hips {
        match h {
            HipsId::Setup => &self.hips_setup,
            HipsId::Hub(i) => &self.hips_hubs[i],
        }
    }

    pub fn hips_mut(&mut self, h: HipsId) -> &mut Hips {
        match h {
            HipsId::Setup => &mut self.hips_setup,
            HipsId::Hub(i) => &mut self.hips_hubs[i],
        }
    }

    pub fn base(&self) -> Bone {
        self.cfg.base_transform
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.get_ScaleReference()
    pub fn scale_reference(&self) -> f32 {
        self.final_scale_reference * self.sk.lossy_scale(self.base()).x
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.get_DynamicYScale()
    pub fn dynamic_y_scale(&self) -> f32 {
        self.sk.lossy_scale(self.base()).y / self.initial_base_scale.y
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.get_HipsAdjustingBlend()
    pub fn hips_adjusting_blend(&self) -> f32 {
        if !self.cfg.flags.use_hips { 0.0 } else { 1.0 }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.get_HipsBlendWeight()
    pub fn hips_blend_weight(&self) -> f32 {
        (f64::from(self.main_blend) * f64::from(self.hips_adjusting_blend()) * f64::from(self.cfg.f.hips_height_step_blend)) as f32
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.get_GlueBlend()
    pub fn glue_blend(&self) -> f32 {
        if !self.cfg.flags.use_gluing {
            return 0.0;
        }
        (f64::from(self.main_blend) * f64::from(self.cfg.f.main_glue_blend) * f64::from(self.cfg.f.additional_glue_blend)) as f32
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.ToRootLocalSpace(Vector3)
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.ToRootLocalSpace(Vector3)
    // TODO(exact): vanilla multiplies `worldToLocalMatrix` (MultiplyPoint3x4) cached by RefreshMatrices;
    // this inverts the live base Transform chain (LocalWorldUp is on: the same transform).
    pub fn to_root_local(&self, p: Vec3) -> Vec3 {
        self.sk.inverse_transform_point(self.base(), p)
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.ToRootLocalSpaceVec(Vector3)
    // TODO(exact): `worldToLocalMatrix.MultiplyVector`; see `to_root_local`.
    pub fn to_root_local_vec(&self, v: Vec3) -> Vec3 {
        self.sk.inverse_transform_vector(self.base(), v)
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.RootToWorldSpace(Vector3)
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.RootSpaceToWorld(Vector3)
    // TODO(exact): `localToWorldMatrix.MultiplyPoint3x4`; see `to_root_local`.
    pub fn root_to_world(&self, p: Vec3) -> Vec3 {
        self.sk.transform_point(self.base(), p)
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.RootToWorldSpaceVec(Vector3)
    // TODO(exact): `localToWorldMatrix.MultiplyVector`; see `to_root_local`.
    pub fn root_to_world_vec(&self, v: Vec3) -> Vec3 {
        self.sk.transform_vector(self.base(), v)
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.RefreshMatrices() — `LocalWorldUp` (the
    /// horse's): `Up = BaseTransform.up`; the matrices are the base Transform's (`to_root_local`).
    pub fn refresh_matrices(&mut self, env: &dyn super::LegsEnv) {
        if self.cfg.flags.local_world_up {
            self.up = self.sk.up(self.base());
        } else {
            // TODO(exact): the !LocalWorldUp cast matrix (TRS of a ProjectOnPlane forward) is unported.
            let _ = env;
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.ValueTowards(Vector3&,Vector3,Vector3&,Single)
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.ValueTowards(Vector3&,Vector3,Vector3&,Single,Single)
    pub fn value_towards(&self, env: &dyn super::LegsEnv, value: &mut Vec3, target: Vec3, sd: &mut Vec3, duration: f32) {
        if duration < 1.0 {
            *value = env.u_smooth_damp_v(*value, target, sd, duration, 10_000_000.0, self.delta_time);
        } else {
            *value = target;
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.GetLandingBoost()
    pub fn landing_boost(&self, env: &dyn super::LegsEnv) -> f32 {
        let s = self.cfg.f.hips_height_step_speed;
        if self.grounded && self.grounded_time < 0.2 {
            return mathf::max(s, env.u_lerp_unclamped(s, 0.95, 0.9));
        }
        s
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsToGroundDistance()
    pub fn hips_to_ground_distance(&self) -> f32 {
        super::distance(self.sk.position(self.base()), self.sk.position(self.cfg.hips))
    }

    /// `HipsToGroundDistanceLocal()`
    pub fn hips_to_ground_distance_local(&self) -> f32 {
        self.sk.inverse_transform_point(self.base(), self.sk.position(self.cfg.hips)).y
    }

    pub fn calibrate_mode(&self) -> Calibrate {
        self.cfg.calibrate
    }
}
