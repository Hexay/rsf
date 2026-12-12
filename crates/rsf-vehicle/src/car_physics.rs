//! `CarPhysics<ModularCar>`'s server side, its types and env: sleep, steering, wheel torques (`car_physics_update`)
//! and CarPhysics' own tyre forces (`car_tyres`) over a Rigidbody and its WheelColliders behind [`CarPhysicsEnv`]
//! (rsf-server vehicle/car_px.rs). Mono evaluates a float expression in double and rounds at the store: `w` marks those.

use crate::math::V3;
use crate::terrain::Surface;

pub(crate) fn w(x: f32) -> f64 {
    f64::from(x)
}

/// `CarSettings` (entities.json `carSettings`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Settings {
    pub anti_roll: f32,
    pub base_angular_damping: f32,
    pub brake_force_multiplier: f32,
    pub can_sleep: bool,
    pub disable_handbrakes: bool,
    pub drift_lerp_speed: f32,
    pub drift_recovery_speed: f32,
    pub drive_force_to_max_slip: f32,
    pub front_traction: f32,
    pub handbrake_grip_multiplier: f32,
    pub handling_bias: f32,
    pub kinematic_while_asleep: bool,
    pub max_drive_slip: f32,
    pub max_steer_angle: f32,
    pub min_steer_limit_angle: f32,
    pub min_steer_limit_speed: f32,
    pub rear_traction: f32,
    pub rear_wheel_steer: f32,
    pub retain_lerp_speed: bool,
    pub reverse_percent_speed: f32,
    pub rolling_resistance: f32,
    pub steer_limit_lerp_penalty: f32,
    pub steer_max_lerp_speed: f32,
    pub steer_min_lerp_speed: f32,
    pub steer_return_lerp_speed: f32,
    pub steering_assist: bool,
    pub steering_assist_ratio: f32,
    pub steering_limit: bool,
    pub tank_steering: bool,
}

/// `CarWheel`'s fields CarPhysics reads.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CarWheel {
    pub steer_wheel: bool,
    pub power_wheel: bool,
    pub tyre_friction: f32,
}

/// `WheelHit` as `GetGroundHit` fills it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WheelHit {
    pub point: V3,
    pub normal: V3,
    pub forward_dir: V3,
    pub sideways_dir: V3,
    pub force: f32,
}

/// `ServerWheelData`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelData {
    pub is_grounded: bool,
    pub downforce: f32,
    pub force_distance: f32,
    pub hit: WheelHit,
    pub local_rig_force: [f32; 2],
    pub local_velocity: [f32; 2],
    pub angular_velocity: f32,
    pub origin: V3,
    pub tyre_force: [f32; 2],
    pub tyre_slip: [f32; 2],
    pub velocity: V3,
    pub is_braking: bool,
    pub has_throttle_input: bool,
    pub is_front_wheel: bool,
    pub is_left_wheel: bool,
    pub handbrake_grip_current: f32,
    pub is_handbrake_locked: bool,
}

/// `CarPhysics`' fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    pub wheels: Vec<WheelData>,
    pub speed_angle: f32,
    pub was_sleeping: bool,
    pub has_driver: bool,
    pub had_driver: bool,
    pub steer_lerp_speed: f32,
    pub last_moving_time: f32,
    pub prev_local_com: V3,
    pub mid_wheel_pos: f32,
    pub slow_speed_exit_flag: bool,
    /// `timeSinceWaterCheck`'s zero time; `None`: `float.MaxValue` (never checked).
    pub water_checked_at: Option<f32>,
    pub drive_wheel_velocity: f32,
    pub drive_wheel_slip: f32,
    pub steer_angle: f32,
    pub tank_throttle_left: f32,
    pub tank_throttle_right: f32,
}

pub trait CarPhysicsEnv {
    fn time(&self) -> f32;
    fn has_driver(&mut self) -> bool;
    fn is_on(&mut self) -> bool;
    fn throttle_input(&mut self) -> f32;
    fn brake_input(&mut self) -> f32;
    fn steer_input(&mut self) -> f32;
    fn handbrake_input(&mut self) -> bool;
    /// `car is IHandbrakeCar` (a modular car; not a bike).
    fn handbrake_car(&mut self) -> bool {
        true
    }
    fn max_drive_force(&mut self) -> f32;
    fn max_forward_speed(&mut self) -> f32;
    fn adjusted_drive_force(&mut self, abs_speed: f32, top_speed: f32) -> f32;
    fn steer_speed_mod(&mut self) -> bool;
    fn steer_max_mult(&mut self, speed: f32) -> f32;
    fn modified_drag(&mut self) -> f32;
    fn water_factor(&mut self) -> f32;
    /// `FindTrigger<TriggerVehicleDrag>`'s `vehicleDrag`.
    fn vehicle_drag_trigger(&mut self) -> Option<f32>;
    fn on_surface(&mut self) -> Surface;
    /// `(float)timeSinceLastPush`
    fn time_since_last_push(&mut self) -> f32;
    /// `(GetParentEntity() as BaseVehicle).IsValid()`
    fn parent_is_vehicle(&mut self) -> bool;
    /// ConVar `vehicle.disable_wheels_when_sleeping`.
    fn disable_wheels_when_sleeping(&mut self) -> bool;
    fn gravity_y(&mut self) -> f32;
    fn is_sleeping(&mut self) -> bool;
    fn wake_up(&mut self);
    fn sleep(&mut self);
    fn is_kinematic(&mut self) -> bool;
    fn set_kinematic(&mut self, on: bool);
    fn linear_velocity(&mut self) -> V3;
    fn angular_velocity(&mut self) -> V3;
    fn mass(&mut self) -> f32;
    fn center_of_mass(&mut self) -> V3;
    fn set_damping(&mut self, linear: f32, angular: f32);
    fn point_velocity(&mut self, p: V3) -> V3;
    fn add_force_at_position(&mut self, force: V3, p: V3);
    /// The car transform's `forward`, `right`, `InverseTransformPoint(p)`.
    fn forward(&mut self) -> V3;
    fn right(&mut self) -> V3;
    fn inverse_transform_point(&mut self, p: V3) -> V3;
    /// `GetGroundHit`: `None` when not grounded.
    fn ground_hit(&mut self, wheel: usize) -> Option<WheelHit>;
    /// The wheel collider transform's `TransformPoint(center)`, `up`, `forward`, `position`.
    fn wheel_origin(&mut self, wheel: usize) -> V3;
    fn wheel_up(&mut self, wheel: usize) -> V3;
    fn wheel_forward(&mut self, wheel: usize) -> V3;
    fn wheel_position(&mut self, wheel: usize) -> V3;
    /// `radius`, `suspensionDistance`, `suspensionSpring.targetPosition`, `sprungMass`.
    fn wheel_geometry(&mut self, wheel: usize) -> (f32, f32, f32, f32);
    fn wheel_enabled(&mut self, wheel: usize) -> bool;
    fn set_wheel_enabled(&mut self, wheel: usize, on: bool);
    /// `motorTorque`, `brakeTorque`, and `steerAngle` (degrees) when given.
    fn set_wheel_torques(&mut self, wheel: usize, motor: f32, brake: f32, steer: Option<f32>);
    /// `GamePhysics.Trace(new Ray(origin, dir), 0, out hit, max, mask, Ignore)`: point and normal.
    fn trace(&mut self, origin: V3, dir: V3, max: f32, mask: i32) -> Option<(V3, V3)>;
}
