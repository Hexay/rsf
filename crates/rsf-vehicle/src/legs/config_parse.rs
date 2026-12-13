//! Reading [`Config`] from a truth `legs.json` (`LegsDump.cs`).

use rsf_unity::unity::transform::Local;
use serde_json::Value;

use super::config::{
    BonePose, Calibrate, Config, Flags, GlueMode, HORSE_JSON, LegConfig, NoRaycastBehaviour, RaycastStartHeight, RaycastStyle, ReferencePose,
    ScaleReferenceMode, StepAnimating, floats, num,
};
use super::ik_bone::HintMode;
use super::muscle::MuscleSettings;
use super::skeleton::{Bone, Node, Skeleton};
use super::{Quat, TriggerInteraction, Vec3, quat, v3};

fn vec(v: &Value) -> Vec3 {
    v3(num(&v["x"]), num(&v["y"]), num(&v["z"]))
}

fn rot(v: &Value) -> Quat {
    quat(num(&v["x"]), num(&v["y"]), num(&v["z"]), num(&v["w"]))
}

fn curve(v: &Value) -> Vec<[f32; 4]> {
    v.as_array().map_or_else(Vec::new, |keys| keys.iter().map(|k| [num(&k[0]), num(&k[1]), num(&k[2]), num(&k[3])]).collect())
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn bone(sk: &Skeleton, v: &Value) -> Option<Bone> {
    v.get("$transform").and_then(Value::as_str).and_then(|p| sk.find(p))
}

fn skeleton(nodes: &Value) -> Skeleton {
    let list = nodes.as_array().map_or(&[][..], Vec::as_slice);
    let paths: Vec<&str> = list.iter().map(|n| text(&n["path"])).collect();
    let nodes = list
        .iter()
        .map(|n| Node {
            path: text(&n["path"]).to_owned(),
            parent: n["parent"].as_str().and_then(|p| paths.iter().position(|q| *q == p)),
            local: Local { position: vec(&n["localPosition"]), rotation: rot(&n["localRotation"]), scale: vec(&n["localScale"]) },
        })
        .collect();
    Skeleton { nodes }
}

fn bone_pose(sk: &Skeleton, v: &Value) -> BonePose {
    BonePose { source: bone(sk, &v["SourceTransform"]), rotation_in_root: rot(&v["RotationInRoot"]), position_in_root: vec(&v["PositionInRoot"]) }
}

fn reference_pose(sk: &Skeleton, v: &Value) -> ReferencePose {
    let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    ReferencePose {
        main_hips: Some(bone_pose(sk, &v["MainHipsPose"])),
        hips: list("HipsPoses").iter().map(|p| bone_pose(sk, p)).collect(),
        legs: list("LegPoses")
            .iter()
            .map(|l| ["UpperLegPose", "LowerLegPose", "AnklePose", "FeetPose"].map(|k| bone_pose(sk, &l[k])))
            .collect(),
    }
}

fn muscle(v: &Value) -> MuscleSettings {
    MuscleSettings { acceleration: num(&v["Acceleration"]), acceleration_limit: num(&v["AccelerationLimit"]), damping: num(&v["Damping"]), brake_power: num(&v["BrakePower"]) }
}

fn leg(sk: &Skeleton, l: &Value) -> Option<LegConfig> {
    Some(LegConfig {
        bone_start: bone(sk, &l["BoneStart"])?,
        bone_mid: bone(sk, &l["BoneMid"])?,
        bone_end: bone(sk, &l["BoneEnd"])?,
        right_side: text(&l["Side"]) == "Right",
        opposite_leg_index: l["OppositeLegIndex"].as_i64().unwrap_or(-1) as i32,
        leg_blend_weight: num(&l["LegBlendWeight"]),
        leg_move_speed_multiplier: num(&l["LegMoveSpeedMultiplier"]),
        leg_raise_multiplier: num(&l["LegRaiseMultiplier"]),
        glue_threshold_multiplier: num(&l["GlueThresholdMultiplier"]),
        glue_point_offset: [num(&l["GluePointOffset"]["x"]), num(&l["GluePointOffset"]["y"])],
        leg_stretch_multiplier: num(&l["LegStretchMultiplier"]),
        foot_pitch_offset: num(&l["FootPitchOffset"]),
        use_feet: l["UseFeet"].as_bool().unwrap_or(false),
        feet_sensitivity: num(&l["FeetSensitivity"]),
        inverse_hint: l["InverseHint"].as_bool().unwrap_or(false),
        ankle_to_heel: vec(&l["AnkleToHeel"]),
        ankle_to_feet_end: vec(&l["AnkleToFeetEnd"]),
        ankle_right: vec(&l["AnkleRight"]),
        ankle_up: vec(&l["AnkleUp"]),
        ankle_forward: vec(&l["AnkleForward"]),
        foot_middle_position: num(&l["FootMiddlePosition"]),
        final_ik_pos: vec(&l["_FinalIKPos"]),
    })
}

fn step(v: &Value) -> StepAnimating {
    StepAnimating {
        step_move_duration: num(&v["StepMoveDuration"]),
        move_to_goal_curve: curve(&v["MoveToGoalCurve"]),
        spherize_track: curve(&v["SpherizeTrack"]),
        spherize_power: num(&v["SpherizePower"]),
        min_foot_raise: num(&v["MinFootRaise"]),
        max_foot_raise: num(&v["MaxFootRaise"]),
        raise_y_axis_curve: curve(&v["RaiseYAxisCurve"]),
        allow_speedups: num(&v["AllowSpeedups"]),
        allow_detach_before: num(&v["AllowDetachBefore"]),
        foot_rotation_curve: curve(&v["FootRotationCurve"]),
        push_hips_on_move_curve: curve(&v["PushHipsOnMoveCurve"]),
    }
}

fn flags(a: &Value) -> Flags {
    let flag = |k: &str| a[k].as_bool().unwrap_or(false);
    Flags {
        animate_feet: flag("AnimateFeet"),
        animate_physics: flag("AnimatePhysics"),
        delayed_initialization: flag("DelayedInitialization"),
        disable_custom_modules: flag("DisableCustomModules"),
        glue_only_on_idle: flag("GlueOnlyOnIdle"),
        gluing_floor_level_use_on_moving: flag("GluingFloorLevelUseOnMoving"),
        local_world_up: flag("LocalWorldUp"),
        normalize_push: flag("NormalizePush"),
        only_local_animation: flag("OnlyLocalAnimation"),
        step_event_on_landing: flag("StepEventOnLanding"),
        unscaled_delta_time: flag("UnscaledDeltaTime"),
        use_gluing: flag("UseGluing"),
        use_hips: flag("UseHips"),
        use_raycasts_for_is_grounded: flag("UseRaycastsForIsGrounded"),
        use_rigidbody_velocity_for_is_moving: flag("UseRigidbodyVelocityForIsMoving"),
        use_step_points_overlap_radius_on_moving: flag("UseStepPointsOverlapRadiusOnMoving"),
    }
}

impl Config {
    /// The first `LegsAnimator` of a truth `legs.json`; `None`: missing or a leg bone unresolved.
    pub fn parse(json: &str) -> Option<Self> {
        let root: Value = serde_json::from_str(json).ok()?;
        let sk = skeleton(&root["nodes"]);
        let a = root["legsAnimators"].get(0)?;
        let legs = a["Legs"].as_array()?.iter().map(|l| leg(&sk, l)).collect::<Option<Vec<_>>>()?;
        let hs = &a["HipsSetup"];
        let mi = &a["MotionInfluence"];
        Some(Config {
            base_transform: bone(&sk, &a["baseTransform"])?,
            hips: bone(&sk, &a["Hips"])?,
            extra_hips_hubs: a["ExtraHipsHubs"].as_array().map_or_else(Vec::new, |l| l.iter().filter_map(|t| bone(&sk, t)).collect()),
            spine_bone: bone(&sk, &a["SpineBone"]),
            chest_bone: bone(&sk, &a["ChestBone"]),
            legs,
            step: step(&a["BaseLegAnimating"]),
            setup_pose: reference_pose(&sk, &a["setupPose"]),
            hubs_back_bones_blend: curve(&a["HubsBackBonesBlend"]),
            hips_elasticity_blend: num(&hs["HipsElasticityBlend"]),
            hips_muscle: muscle(&hs["HipsMuscle"]),
            hips_rot_muscle: muscle(&hs["HipsRotMuscle"]),
            motion_advanced: mi["AdvancedInfluence"].as_bool().unwrap_or(false),
            motion_axis: vec(&mi["AxisMotionInfluence"]),
            motion_axis_back: vec(&mi["AxisMotionInfluenceBackwards"]),
            modules: a["CustomModules"].as_array().map_or_else(Vec::new, |l| {
                l.iter().map(|m| (m["Enabled"].as_bool().unwrap_or(false), text(&m["ModuleReference"]["$type"]).to_owned())).collect()
            }),
            calibrate: match text(&a["Calibrate"]) {
                "None" => Calibrate::None,
                "FixedCalibrate" => Calibrate::FixedCalibrate,
                _ => Calibrate::Calibrate,
            },
            glue_mode: match text(&a["GlueMode"]) {
                "Idle" => GlueMode::Idle,
                "Moving" => GlueMode::Moving,
                _ => GlueMode::Automatic,
            },
            hips_adjust_follow_leg_height: text(&a["HipsAdjustStyle"]) == "FollowLegHeight",
            hips_hubs_detailed: text(&a["HipsHubsHandling"]) == "Detailed",
            stability_universal: text(&a["StabilityAlgorithm"]) == "Universal",
            ik_hint_mode: match text(&a["IKHintMode"]) {
                "MiddleForward" => HintMode::MiddleForward,
                "MiddleBack" => HintMode::MiddleBack,
                "OnGoal" => HintMode::OnGoal,
                "EndForward" => HintMode::EndForward,
                "Leg" => HintMode::Leg,
                "UnityHumanoidIK" => HintMode::UnityHumanoidIK,
                _ => HintMode::Default,
            },
            no_raycast: match text(&a["NoRaycastGroundBehaviour"]) {
                "ZeroFloorSteps" => NoRaycastBehaviour::ZeroFloorSteps,
                "KeepAttached" => NoRaycastBehaviour::KeepAttached,
                _ => NoRaycastBehaviour::Detach,
            },
            raycast_trigger: match text(&a["RaycastHitTrigger"]) {
                "UseGlobal" => TriggerInteraction::UseGlobal,
                "Collide" => TriggerInteraction::Collide,
                _ => TriggerInteraction::Ignore,
            },
            spherecast: text(&a["RaycastShape"]) == "Spherecast",
            raycast_start_height: match text(&a["RaycastStartHeight"]) {
                "StaticScaleReference" => RaycastStartHeight::StaticScaleReference,
                "FirstBone" => RaycastStartHeight::FirstBone,
                _ => RaycastStartHeight::Hips,
            },
            raycast_style: match text(&a["RaycastStyle"]) {
                "OriginToFoot" => RaycastStyle::OriginToFoot,
                "OriginToFoot_DownOnNeed" => RaycastStyle::OriginToFootDownOnNeed,
                "AlongBones" => RaycastStyle::AlongBones,
                "NoRaycasting" => RaycastStyle::NoRaycasting,
                _ => RaycastStyle::StraightDown,
            },
            scale_reference_mode: match text(&a["ScaleReferenceMode"]) {
                "PelvisToGroundDistance" => ScaleReferenceMode::PelvisToGroundDistance,
                "FirstLegLength" => ScaleReferenceMode::FirstLegLength,
                "Custom" => ScaleReferenceMode::Custom,
                _ => ScaleReferenceMode::PelvisLegAverage,
            },
            ground_mask: a["GroundMask"].as_i64().unwrap_or(1) as i32,
            extra_pelvis_offset: vec(&a["ExtraPelvisOffset"]),
            flags: flags(a),
            f: floats(a),
            skeleton: sk,
        })
    }

    /// The RidableHorse prefab's (crates/rsf-vehicle/data/ridablehorse.json).
    pub fn horse() -> Option<Self> {
        Self::parse(HORSE_JSON)
    }
}
