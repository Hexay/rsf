//! The horse's `LegsAnimator` serialized configuration and bone tree, read from the truth dump
//! (`LegsDump.cs` → crates/rsf-vehicle/data/ridablehorse.json): field names are vanilla's, Transforms are paths.
//! Parsing is in `config_parse`.

use serde_json::Value;

use super::ik_bone::HintMode;
use super::muscle::MuscleSettings;
use super::skeleton::{Bone, Skeleton};
use super::{Quat, TriggerInteraction, Vec3};

/// Gotcha: kept inside the package; cargo's dep-info stores an outside path absolute, so any other checkout rebuilds.
pub const HORSE_JSON: &str = include_str!("../../data/ridablehorse.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Calibrate {
    None,
    Calibrate,
    FixedCalibrate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GlueMode {
    #[default]
    Idle,
    Moving,
    Automatic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleReferenceMode {
    PelvisToGroundDistance,
    FirstLegLength,
    Custom,
    PelvisLegAverage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaycastStartHeight {
    Hips,
    StaticScaleReference,
    FirstBone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaycastStyle {
    StraightDown,
    OriginToFoot,
    OriginToFootDownOnNeed,
    AlongBones,
    NoRaycasting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoRaycastBehaviour {
    Detach,
    ZeroFloorSteps,
    KeepAttached,
}

/// `LegStepAnimatingParameters` (curves as `[time, value, in, out]` keys).
#[derive(Debug, Clone, PartialEq)]
pub struct StepAnimating {
    pub step_move_duration: f32,
    pub move_to_goal_curve: Vec<[f32; 4]>,
    pub spherize_track: Vec<[f32; 4]>,
    pub spherize_power: f32,
    pub min_foot_raise: f32,
    pub max_foot_raise: f32,
    pub raise_y_axis_curve: Vec<[f32; 4]>,
    pub allow_speedups: f32,
    pub allow_detach_before: f32,
    pub foot_rotation_curve: Vec<[f32; 4]>,
    pub push_hips_on_move_curve: Vec<[f32; 4]>,
}

/// One serialized `Leg`.
#[derive(Debug, Clone, PartialEq)]
pub struct LegConfig {
    pub bone_start: Bone,
    pub bone_mid: Bone,
    pub bone_end: Bone,
    pub right_side: bool,
    pub opposite_leg_index: i32,
    pub leg_blend_weight: f32,
    pub leg_move_speed_multiplier: f32,
    pub leg_raise_multiplier: f32,
    pub glue_threshold_multiplier: f32,
    pub glue_point_offset: [f32; 2],
    pub leg_stretch_multiplier: f32,
    pub foot_pitch_offset: f32,
    pub use_feet: bool,
    pub feet_sensitivity: f32,
    pub inverse_hint: bool,
    pub ankle_to_heel: Vec3,
    pub ankle_to_feet_end: Vec3,
    pub ankle_right: Vec3,
    pub ankle_up: Vec3,
    pub ankle_forward: Vec3,
    pub foot_middle_position: f32,
    pub final_ik_pos: Vec3,
}

/// `ReferencePose.BonePoseReference`
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BonePose {
    pub source: Option<Bone>,
    pub rotation_in_root: Quat,
    pub position_in_root: Vec3,
}

/// `ReferencePose`: legs as `[upper, lower, ankle, feet]`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReferencePose {
    pub main_hips: Option<BonePose>,
    pub hips: Vec<BonePose>,
    pub legs: Vec<[BonePose; 4]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub skeleton: Skeleton,
    pub base_transform: Bone,
    pub hips: Bone,
    pub extra_hips_hubs: Vec<Bone>,
    pub spine_bone: Option<Bone>,
    pub chest_bone: Option<Bone>,
    pub legs: Vec<LegConfig>,
    pub step: StepAnimating,
    pub setup_pose: ReferencePose,
    pub hubs_back_bones_blend: Vec<[f32; 4]>,
    pub hips_elasticity_blend: f32,
    pub hips_muscle: MuscleSettings,
    pub hips_rot_muscle: MuscleSettings,
    pub motion_advanced: bool,
    pub motion_axis: Vec3,
    pub motion_axis_back: Vec3,
    /// `(Enabled, ModuleReference type)` per `CustomModules` entry.
    pub modules: Vec<(bool, String)>,
    pub calibrate: Calibrate,
    pub glue_mode: GlueMode,
    pub hips_adjust_follow_leg_height: bool,
    pub hips_hubs_detailed: bool,
    pub stability_universal: bool,
    pub ik_hint_mode: HintMode,
    pub no_raycast: NoRaycastBehaviour,
    pub raycast_trigger: TriggerInteraction,
    pub spherecast: bool,
    pub raycast_start_height: RaycastStartHeight,
    pub raycast_style: RaycastStyle,
    pub scale_reference_mode: ScaleReferenceMode,
    pub ground_mask: i32,
    pub extra_pelvis_offset: Vec3,
    pub flags: Flags,
    pub f: Floats,
}

/// The `LegsAnimator` bool settings.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Flags {
    pub animate_feet: bool,
    pub animate_physics: bool,
    pub delayed_initialization: bool,
    pub disable_custom_modules: bool,
    pub glue_only_on_idle: bool,
    pub gluing_floor_level_use_on_moving: bool,
    pub local_world_up: bool,
    pub normalize_push: bool,
    pub only_local_animation: bool,
    pub step_event_on_landing: bool,
    pub unscaled_delta_time: bool,
    pub use_gluing: bool,
    pub use_hips: bool,
    pub use_raycasts_for_is_grounded: bool,
    pub use_rigidbody_velocity_for_is_moving: bool,
    pub use_step_points_overlap_radius_on_moving: bool,
}

macro_rules! floats {
    ($($field:ident = $key:literal),* $(,)?) => {
        /// The `LegsAnimator` float settings.
        #[derive(Debug, Clone, Copy, PartialEq, Default)]
        pub struct Floats { $(pub $field: f32,)* }
        pub(super) fn floats(a: &Value) -> Floats { Floats { $($field: num(&a[$key]),)* } }
    };
}

floats! {
    additional_glue_blend = "AdditionalGlueBlend", allow_glue_below_foot = "AllowGlueBelowFoot",
    allow_glue_drag = "AllowGlueDrag", animation_floor_level = "AnimationFloorLevel",
    animation_is_stable_pose = "AnimationIsStablePose", body_step_down = "BodyStepDown",
    cast_distance = "CastDistance", custom_scale_reference_value = "customScaleReferenceValue",
    event_execute_sooner = "EventExecuteSooner", fade_off_at_distance = "FadeOffAtDistance",
    feet_y_offset = "FeetYOffset", foot_align_rapidity = "FootAlignRapidity",
    foot_rotation_blend = "FootRotationBlend", glue_fade_in_speed = "GlueFadeInSpeed",
    glue_fade_out_speed = "GlueFadeOutSpeed", glue_range_threshold = "GlueRangeThreshold",
    gluing_floor_level = "GluingFloorLevel", gluing_floor_level_on_moving = "GluingFloorLevelOnMoving",
    hips_height_step_blend = "HipsHeightStepBlend", hips_height_step_speed = "HipsHeightStepSpeed",
    hips_hubs_blend = "HipsHubsBlend", hips_stretch_preventer = "HipsStretchPreventer",
    hub_back_bones_elasticity = "HubBackBonesElasticity", impulses_damp_up_pushes = "ImpulsesDampUpPushes",
    impulses_duration_multiplier = "ImpulsesDurationMultiplier", impulses_power_multiplier = "ImpulsesPowerMultiplier",
    is_moving_fade_speed = "IsMovingFadeSpeed", leg_elevate_blend = "LegElevateBlend",
    leg_elevate_height_limit = "LegElevateHeightLimit", legs_animator_blend = "LegsAnimatorBlend",
    limit_feet_yaw = "LimitFeetYaw", limit_leg_stretch = "LimitLegStretch", main_glue_blend = "MainGlueBlend",
    max_body_step_up = "MaxBodyStepUp", no_raycast_keep_attached_until_stretch = "NoRaycast_KeepAttachedUntilStretch",
    push_hips_on_leg_move = "PushHipsOnLegMove", push_reaction_speed = "PushReactionSpeed",
    push_y_blend = "PushYBlend", raycast_start_height_mul = "RaycastStartHeightMul",
    repose_gluing_after = "ReposeGluingAfter", smooth_sudden_steps = "SmoothSuddenSteps",
    spherecast_realign = "SpherecastRealign", spherecast_resize = "SpherecastResize",
    stabilize_center_of_mass = "StabilizeCenterOfMass", stabilize_on_is_moving = "StabilizeOnIsMoving",
    stabilizing_speed = "StabilizingSpeed", step_points_overlap_radius = "StepPointsOverlapRadius",
    step_points_overlap_radius_on_moving = "StepPointsOverlapRadiusOnMoving",
    stretch_preventer_speed = "StretchPreventerSpeed", swing_helper = "SwingHelper", unglue_on = "UnglueOn",
    unground_fade_speed = "UngroundFadeSpeed",
}

pub(super) fn num(v: &Value) -> f32 {
    match v {
        Value::String(s) => s.parse().unwrap_or(f32::NAN),
        v => v.as_f64().map_or(f32::NAN, |f| f as f32),
    }
}
