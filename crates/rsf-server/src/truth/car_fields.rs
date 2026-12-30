//! `ModularCar`'s `carSettings` and `wheelFL/FR/RL/RR`, `Bike`'s and `wheelFront/Rear/Extra`, `MagnetCrane`'s and `BaseSiegeWeapon`'s `wheels` (`CarPhysics`,
//! vehicle/car_px.rs).

use rsf_vehicle::car_physics::{CarWheel, Settings};
use serde_json::Value;

/// The car's settings and its wheels in `GetWheels()` order, each with its WheelCollider's GameObject name.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CarFields {
    pub settings: Settings,
    pub wheels: Vec<(CarWheel, String)>,
    /// A bike's stabiliser and drive tuning.
    pub bike: Option<rsf_vehicle::bike_port::BikeTune>,
    /// A MagnetCrane's `engineKW`.
    pub crane_kw: Option<i32>,
    pub ram: Option<RamIcar>,
    pub snow: Option<rsf_vehicle::snowmobile::SnowTune>,
}

/// A BatteringRam's `engine.engineKW` and `maxForwardSpeed`; its last two wheels are the door's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RamIcar {
    pub engine_kw: i32,
    pub max_forward_speed: f32,
}

fn bike_tune(v: &Value, settings: &Settings) -> rsf_vehicle::bike_port::BikeTune {
    rsf_vehicle::bike_port::BikeTune {
        engine_kw: v.get("engineKW").and_then(Value::as_i64).unwrap_or(0) as i32,
        pitch_stab_p: f(v, "pitchStabP"),
        pitch_stab_d: f(v, "pitchStabD"),
        two_wheel_roll_stab_p: f(v, "twoWheelRollStabP"),
        two_wheel_roll_stab_d: f(v, "twoWheelRollStabD"),
        many_wheel_stab_p: f(v, "manyWheelStabP"),
        many_wheel_stab_d: f(v, "manyWheelStabD"),
        air_control_torque_power: f(v, "airControlTorquePower"),
        sprint_boost_percent: f(v, "sprintBoostPercent"),
        max_lean_speed: f(v, "maxLeanSpeed"),
        left_max_lean: f(v, "leftMaxLean"),
        right_max_lean: f(v, "rightMaxLean"),
        snowmobile_driving_style: b(v, "snowmobileDrivingStyle"),
        has_sidecar: v.get("sidecarPhysicsHinge").is_some_and(|h| !h.is_null()),
        max_steer_angle: settings.max_steer_angle,
    }
}

fn f(v: &Value, k: &str) -> f32 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

fn b(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

/// `Snowmobile.GetWheels()`
const SNOW_WHEELS: [&str; 6] = ["wheelSkiFL", "wheelSkiFR", "wheelTreadFL", "wheelTreadFR", "wheelTreadRL", "wheelTreadRR"];

/// `PlayerHelicopter.wheels`; an attack helicopter has none.
fn heli_wheels(v: &Value) -> Vec<(CarWheel, String)> {
    let read = |w: &Value| {
        let collider = w.get("wheelCollider")?.as_str()?.trim_start_matches("WheelCollider:").to_owned();
        Some((CarWheel { steer_wheel: b(w, "steering"), power_wheel: true, tyre_friction: 0.0 }, collider))
    };
    v.get("wheels").and_then(Value::as_array).map(|w| w.iter().filter_map(read).collect()).unwrap_or_default()
}

/// `None` off a `ModularCar`, `Bike`, `Snowmobile`, `MagnetCrane`, `BaseSiegeWeapon`, `PlayerHelicopter` or `RidableHorse` (these two: wheels only).
pub fn parse(v: &Value, chain: &[String]) -> Option<CarFields> {
    let is = |class: &str| chain.iter().any(|c| c == class);
    let (bike, crane, ram) = (is("Bike"), is("MagnetCrane"), is("BatteringRam"));
    let (siege, snow) = (is("BaseSiegeWeapon"), is("Snowmobile"));
    if is("PlayerHelicopter") {
        return Some(CarFields { wheels: heli_wheels(v), ..CarFields::default() });
    }
    if is("RidableHorse") {
        let name = v.get("wheelCollider")?.as_str()?.trim_start_matches("WheelCollider:").to_owned();
        let wheel = CarWheel { steer_wheel: false, power_wheel: true, tyre_friction: 0.0 };
        return Some(CarFields { wheels: vec![(wheel, name)], ..CarFields::default() });
    }
    if !bike && !crane && !siege && !snow && !is("ModularCar") {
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
    let read = |w: &Value| {
        let collider = w.get("wheelCollider")?.as_str()?.trim_start_matches("WheelCollider:").to_owned();
        Some((CarWheel { steer_wheel: b(w, "steerWheel"), power_wheel: b(w, "powerWheel"), tyre_friction: f(w, "tyreFriction") }, collider))
    };
    let wheel = |k: &str| read(v.get(k)?);
    let wheels = if crane || siege {
        v.get("wheels")?.as_array()?.iter().map(read).collect::<Option<Vec<_>>>()?
    } else if bike {
        // Bike.GetWheels: wheelExtra only with its WheelCollider (rsf_vehicle::bike_port::get_wheels)
        let mut w = vec![wheel("wheelFront")?, wheel("wheelRear")?];
        w.extend(wheel("wheelExtra"));
        w
    } else if snow {
        SNOW_WHEELS.iter().map(|k| wheel(k)).collect::<Option<Vec<_>>>()?
    } else {
        ["wheelFL", "wheelFR", "wheelRL", "wheelRR"].iter().map(|k| wheel(k)).collect::<Option<Vec<_>>>()?
    };
    let bike = bike.then(|| bike_tune(v, &settings));
    let kw = |v: &Value| v.get("engineKW").and_then(Value::as_i64).unwrap_or(0) as i32;
    let ram = ram.then(|| RamIcar { engine_kw: v.get("engine").map_or(0, kw), max_forward_speed: f(v, "maxForwardSpeed") });
    let snow = snow.then(|| rsf_vehicle::snowmobile::SnowTune {
        engine_kw: kw(v),
        air_control_stability: f(v, "airControlStability"),
        air_control_power: f(v, "airControlPower"),
    });
    Some(CarFields { settings, wheels, bike, crane_kw: crane.then(|| kw(v)), ram, snow })
}
