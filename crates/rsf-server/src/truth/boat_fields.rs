//! `BaseBoat`'s thrust and correction force fields (`item_physics::physx::boat_forces`), C# initializers as defaults.

use rsf_vehicle::balloon_lift::BalloonFields;
use rsf_vehicle::boat_port::{Correction, CorrectionForceMode};
use rsf_vehicle::dpv_drive::DpvFields;
use rsf_vehicle::sub_drive::SubFields;
use serde_json::Value;

/// `BaseSubmarine`'s own fields (`item_physics::physx::sub_drive`), C# initializers as defaults.
pub(super) fn parse_sub(v: &Value, chain: &[String]) -> Option<SubFields> {
    if !chain.iter().any(|c| c == "BaseSubmarine") {
        return None;
    }
    let f = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d) as f32;
    Some(SubFields {
        engine_kw: f("engineKW", 200.0),
        turn_power: f("turnPower", 0.25),
        depth_change_target_speed: f("depthChangeTargetSpeed", 1.0),
        max_rudder_angle: f("maxRudderAngle", 35.0),
    })
}

/// `DiverPropulsionVehicle`'s own fields (`item_physics::physx::dpv_drive`), C# initializers as defaults.
pub(super) fn parse_dpv(v: &Value, chain: &[String]) -> Option<DpvFields> {
    if !chain.iter().any(|c| c == "DiverPropulsionVehicle") {
        return None;
    }
    let f = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d) as f32;
    Some(DpvFields {
        engine_kw: f("engineKW", 25.0),
        turn_power: f("turnPower", 0.1),
        depth_change_target_speed: f("depthChangeTargetSpeed", 1.0),
        min_water_depth: f("minWaterDepth", 0.75),
        rot_stability: f("rotStability", 0.05),
        rot_power: f("rotPower", 1.0),
        rot_target_change_rate: f("rotTargetChangeRate", 1.0),
        vert_stability: f("vertStability", 0.1),
        max_pitch: f("maxPitchDegrees", 20.0),
        max_roll: f("maxRollDegrees", 30.0),
    })
}

/// `HotAirBalloon`'s own fields (`item_physics::physx::balloon`), C# initializers as defaults.
pub(super) fn parse_balloon(v: &Value, chain: &[String]) -> Option<BalloonFields> {
    if !chain.iter().any(|c| c == "HotAirBalloon") {
        return None;
    }
    let f = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d) as f32;
    Some(BalloonFields { lift_amount: f("liftAmount", 10.0), wind_force: f("windForce", 30_000.0) })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoatFields {
    pub engine_thrust: f32,
    pub steering_scale: f32,
    pub correction: Correction,
    pub paddle: PaddleFields,
}

/// `Kayak`'s `forwardPaddleForce`, `multiDriverPaddleForceMultiplier`, `rotatePaddleForce`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaddleFields {
    pub forward: f32,
    pub shared: f32,
    pub rotate: f32,
}

/// `BoatBuildingStation`'s own fields; items by shortname.
#[derive(Debug, Clone, PartialEq)]
pub struct StationFields {
    pub is_static: bool,
    pub boat_prefab: String,
    pub required_items: Vec<String>,
    pub propulsion_items: Vec<String>,
    /// `StationNettingPlayerTriggers`, by GameObject.
    pub netting_player_triggers: Vec<String>,
    /// `AutoClosePlayerTrigger`, by GameObject.
    pub auto_close_player_trigger: Option<String>,
}

impl StationFields {
    pub(super) fn parse(v: &Value) -> Self {
        let refs = |k: &str, ty: &str| {
            let all = v.get(k).and_then(Value::as_array).into_iter().flatten();
            all.filter_map(|i| Some(i.as_str()?.strip_prefix(ty)?.to_owned())).collect()
        };
        Self {
            is_static: v.get("IsStatic").and_then(Value::as_bool).unwrap_or(false),
            boat_prefab: v.get("BoatPrefab").and_then(Value::as_str).unwrap_or_default().to_owned(),
            required_items: refs("RequiredItems", "item:"),
            propulsion_items: refs("PropulsionItems", "item:"),
            netting_player_triggers: refs("StationNettingPlayerTriggers", "TriggerPlayer:"),
            auto_close_player_trigger: v.get("AutoClosePlayerTrigger").and_then(|t| Some(t.as_str()?.strip_prefix("TriggerPlayer:")?.to_owned())),
        }
    }
}

/// `SteeringWheel`'s lock effects and `finishBuildingEffect`.
#[derive(Debug, Clone, PartialEq)]
pub struct WheelFields {
    pub unlocked: String,
    pub locked: String,
    pub denied: String,
    pub code_changed: String,
    pub shock: String,
    pub finish_building: String,
}

impl WheelFields {
    pub(super) fn parse(v: &Value) -> Self {
        let path = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        Self {
            unlocked: path("effectUnlocked"),
            locked: path("effectLocked"),
            denied: path("effectDenied"),
            code_changed: path("effectCodeChanged"),
            shock: path("effectShock"),
            finish_building: path("finishBuildingEffect"),
        }
    }
}

/// `BoatBuildingBlock`'s own fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoatBlockFields {
    pub contributing_health: f32,
    pub contributing_mass: f32,
    pub hull: bool,
    pub provides_parenting_trigger: bool,
    /// `CachedLocalSnapCardinalDirections`, at most four.
    pub snap_directions: [Option<rsf_physics::Vec3>; 4],
    pub floor: bool,
}

impl BoatBlockFields {
    pub(super) fn parse(v: &Value) -> Self {
        let directions = v.get("CachedLocalSnapCardinalDirections").and_then(Value::as_array);
        Self {
            snap_directions: std::array::from_fn(|i| super::components::vec3(directions?.get(i)?)),
            contributing_health: v.get("ContributingHealth").and_then(Value::as_f64).unwrap_or(50.0) as f32,
            contributing_mass: v.get("ContributingMass").and_then(Value::as_f64).unwrap_or(100.0) as f32,
            hull: v.get("Hull").and_then(Value::as_bool).unwrap_or(false),
            floor: v.get("Floor").and_then(Value::as_bool).unwrap_or(false),
            provides_parenting_trigger: v.get("ProvidesParentingTrigger").and_then(Value::as_bool).unwrap_or(false),
        }
    }
}

pub(super) fn parse(v: &Value, chain: &[String]) -> Option<BoatFields> {
    if !chain.iter().any(|c| c == "BaseBoat") {
        return None;
    }
    let num = |v: Option<&Value>, d: f64| v.and_then(Value::as_f64).unwrap_or(d) as f32;
    let f = |k: &str, d: f64| num(v.get(k), d);
    let xyz = |k: &str| ["x", "y", "z"].map(|c| num(v.get(k).and_then(|o| o.get(c)), 0.0));
    let [min, max, _] = xyz("correctionRange");
    Some(BoatFields {
        engine_thrust: f("engineThrust", 10.0),
        steering_scale: f("steeringScale", 0.1),
        paddle: PaddleFields {
            forward: f("forwardPaddleForce", 5.0),
            shared: f("multiDriverPaddleForceMultiplier", 0.75),
            rotate: f("rotatePaddleForce", 3.0),
        },
        correction: Correction {
            apply_correction_forces: v.get("applyCorrectionForces").and_then(Value::as_bool).unwrap_or(true),
            in_air_pid: xyz("inAirPID"),
            in_air_desired_pitch: f("inAirDesiredPitch", -15.0),
            wave_pid: xyz("wavePID"),
            range: [min, max],
            force_mode: match v.get("correctionForceMode").and_then(Value::as_str) {
                Some("Acceleration") => CorrectionForceMode::Acceleration,
                _ => CorrectionForceMode::Force,
            },
            spring_force: f("correctionSpringForce", 0.0),
            spring_damping: f("correctionSpringDamping", 0.0),
        },
    })
}
