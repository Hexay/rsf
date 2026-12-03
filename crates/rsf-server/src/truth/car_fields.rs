//! `ModularCar`'s `carSettings` and `wheelFL/FR/RL/RR` (`CarPhysics`, vehicle/car_px.rs).

use rsf_vehicle::car_physics::{CarWheel, Settings};
use serde_json::Value;

/// The car's settings and its wheels in `GetWheels()` order, each with its WheelCollider's GameObject name.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CarFields {
    pub settings: Settings,
    pub wheels: Vec<(CarWheel, String)>,
}

fn f(v: &Value, k: &str) -> f32 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

fn b(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

/// `None` off a `ModularCar`.
pub fn parse(v: &Value, chain: &[String]) -> Option<CarFields> {
    if !chain.iter().any(|c| c == "ModularCar") {
        return None;
    }
    let s = v.get("carSettings")?;
    let settings = Settings {
        anti_roll: f(s, "antiRoll"),
        base_angular_damping: f(s, "baseAngularDamping"),
        brake_force_multiplier: f(s, "brakeForceMultiplier"),
        can_sleep: b(s, "canSleep"),
        disable_handbrakes: b(s, "disableHandbrakes"),
        drift_lerp_speed: f(s, "driftLerpSpeed"),
        drift_recovery_speed: f(s, "driftRecoverySpeed"),
        drive_force_to_max_slip: f(s, "driveForceToMaxSlip"),
        front_traction: f(s, "frontTraction"),
        handbrake_grip_multiplier: f(s, "handbrakeGripMultiplier"),
        handling_bias: f(s, "handlingBias"),
        kinematic_while_asleep: b(s, "kinematicWhileAsleep"),
        max_drive_slip: f(s, "maxDriveSlip"),
        max_steer_angle: f(s, "maxSteerAngle"),
        min_steer_limit_angle: f(s, "minSteerLimitAngle"),
        min_steer_limit_speed: f(s, "minSteerLimitSpeed"),
        rear_traction: f(s, "rearTraction"),
        rear_wheel_steer: f(s, "rearWheelSteer"),
        retain_lerp_speed: b(s, "retainLerpSpeed"),
        reverse_percent_speed: f(s, "reversePercentSpeed"),
        rolling_resistance: f(s, "rollingResistance"),
        steer_limit_lerp_penalty: f(s, "steerLimitLerpPenalty"),
        steer_max_lerp_speed: f(s, "steerMaxLerpSpeed"),
        steer_min_lerp_speed: f(s, "steerMinLerpSpeed"),
        steer_return_lerp_speed: f(s, "steerReturnLerpSpeed"),
        steering_assist: b(s, "steeringAssist"),
        steering_assist_ratio: f(s, "steeringAssistRatio"),
        steering_limit: b(s, "steeringLimit"),
        tank_steering: b(s, "tankSteering"),
    };
    let wheels = ["wheelFL", "wheelFR", "wheelRL", "wheelRR"]
        .iter()
        .map(|k| {
            let w = v.get(*k)?;
            let collider = w.get("wheelCollider")?.as_str()?.trim_start_matches("WheelCollider:").to_owned();
            Some((CarWheel { steer_wheel: b(w, "steerWheel"), power_wheel: b(w, "powerWheel"), tyre_friction: f(w, "tyreFriction") }, collider))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(CarFields { settings, wheels })
}
