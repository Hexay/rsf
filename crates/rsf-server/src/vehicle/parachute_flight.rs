//! `Parachute.VehicleFixedUpdate` over the body that carries it: the PhysX actor (`item_physics::physx::parachute`) or,
//! without a PhysX scene, `parachute_body`'s.

use rsf_physics::{Quat, Vec3, v3};
use rsf_unity::mathf::{abs, clamp, clamp01, lerp};
use rsf_unity::unity::builtins::forward;
use rsf_unity::unity::{add_v, euler, euler_angles, native, scale_v, up};
use serde_json::{Map, Value};

use crate::math::curve::evaluate;
use crate::math::unity::transform::{Local, transform_direction};

/// The Rigidbody calls the flight makes.
pub trait FlightBody {
    /// `rigidBody.rotation`
    fn rotation(&self) -> Quat;
    /// `rigidBody.rotation = q`
    /// TODO(exact): `MoveRotation` of a non-kinematic body is taken as this; UnityPlayer's was not read
    fn set_rotation(&mut self, q: Quat);
    fn linear_velocity(&self) -> Vec3;
    fn set_linear_velocity(&mut self, v: Vec3);
    fn set_mass(&mut self, mass: f32);
    fn set_damping(&mut self, linear: f32, angular: f32);
    /// `AddForce(v, ForceMode.VelocityChange)`
    fn add_velocity_change(&mut self, v: Vec3);
    /// `AddTorque(t, ForceMode.Acceleration)`
    fn add_torque_acceleration(&mut self, t: Vec3);
}

type Curve = Vec<[f32; 4]>;

/// The prefab's flight fields (entities.json).
#[derive(Debug, Clone, PartialEq)]
pub struct Tuning {
    damage_tester: f32,
    drag: Curve,
    drag_damage: Curve,
    mass_damage: Curve,
    horizontal_velocity: Curve,
    target_drag: f32,
    target_angular_drag: f32,
    constant_forward_force: f32,
    forward_tilt_acceleration: f32,
    back_input_force_multiplier: f32,
    turn_force: f32,
    upright_lerp_force: f32,
}

impl Tuning {
    /// `None` too for force modes other than the prefab's (VelocityChange forward, Acceleration turning).
    pub fn of(fields: &Map<String, Value>) -> Option<Tuning> {
        let f = |name: &str| fields.get(name)?.as_f64().map(|v| v as f32);
        let curve = |name: &str| -> Option<Curve> { serde_json::from_value(fields.get(name)?.clone()).ok() };
        let mode = |name: &str| fields.get(name).and_then(Value::as_str);
        if mode("ForwardForceMode") != Some("VelocityChange") || mode("TurnForceMode") != Some("Acceleration") {
            return None;
        }
        Some(Tuning {
            damage_tester: f("DamageTester")?,
            drag: curve("DragCurve")?,
            drag_damage: curve("DragDamageCurve")?,
            mass_damage: curve("MassDamageCurve")?,
            horizontal_velocity: curve("DamageHorizontalVelocityCurve")?,
            target_drag: f("TargetDrag")?,
            target_angular_drag: f("TargetAngularDrag")?,
            constant_forward_force: f("ConstantForwardForce")?,
            forward_tilt_acceleration: f("ForwardTiltAcceleration")?,
            back_input_force_multiplier: f("BackInputForceMultiplier")?,
            turn_force: f("TurnForce")?,
            upright_lerp_force: f("UprightLerpForce")?,
        })
    }
}

/// What the step reads of the entity.
#[derive(Debug, Clone, Copy)]
pub struct Inputs {
    pub mount_time: f32,
    pub health_fraction: f32,
    pub lerped_input: [f32; 2],
    /// `transform.rotation`: still the pose of the last physics step while the body turns.
    pub transform: Quat,
    pub fixed_delta: f32,
}

/// Mono's product of two floats, stored as one.
fn mul(a: f32, b: f32) -> f32 {
    (f64::from(a) * f64::from(b)) as f32
}

/// port: Mathx.RemapValClamped (`a != b` here)
#[crate::probe::hit]
pub fn remap_val_clamped(val: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    let [v, a, b] = [val, a, b].map(f64::from);
    let t = clamp(((v - a) / (b - a)) as f32, 0.0, 1.0);
    let [c, d] = [c, d].map(f64::from);
    (c + (d - c) * f64::from(t)) as f32
}

fn turn(body: &mut impl FlightBody, target: impl FnOnce(Vec3) -> Vec3, t: f32) {
    let to = euler(target(euler_angles(body.rotation())));
    body.set_rotation(native::lerp(body.rotation(), to, t));
}

/// port: Parachute.VehicleFixedUpdate — after BaseVehicle's. `FindTrigger<TriggerParachuteForceVolume>` is null: no
/// server bundle holds one.
#[crate::probe::hit]
pub fn vehicle_fixed_update(body: &mut impl FlightBody, k: &Tuning, i: &Inputs) {
    let [x, y] = i.lerped_input;
    let health = mul(i.health_fraction, k.damage_tester);
    let t = evaluate(&k.drag, i.mount_time);
    let drag = evaluate(&k.drag_damage, health);
    body.set_mass(evaluate(&k.mass_damage, health));
    body.set_damping(lerp(0.0, mul(k.target_drag, drag), t), lerp(0.0, mul(k.target_angular_drag, drag), t));
    let opened = clamp01(i.mount_time / 1.0);
    let frame = [Local { position: Vec3::ZERO, rotation: i.transform, scale: Vec3::ONE }];
    let ahead = transform_direction(&frame, forward());
    let tilt = mul(k.forward_tilt_acceleration, clamp(y, 0.0, 1.0));
    let mut force = add_v(scale_v(ahead, k.constant_forward_force), scale_v(ahead, tilt));
    force = scale_v(scale_v(force, i.fixed_delta), opened);
    if y < -0.1 {
        let brake = 1.0 - f64::from(k.back_input_force_multiplier) * f64::from(abs(y));
        force = scale_v(force, brake as f32);
    }
    body.add_velocity_change(scale_v(force, health));
    if x != 0.0 {
        turn(body, |e| v3(e.x, e.y, remap_val_clamped(x, -1.0, 1.0, 40.0, -40.0)), mul(i.fixed_delta, 30.0));
        let twist = f64::from(k.turn_force) * f64::from(health) * f64::from(0.2f32) * f64::from(x);
        body.add_torque_acceleration(transform_direction(&frame, scale_v(up(), twist as f32)));
    }
    if y > 0.0 {
        turn(body, |e| v3(remap_val_clamped(y, -1.0, 1.0, -50.0, 60.0), e.y, e.z), mul(i.fixed_delta, 60.0));
    }
    turn(body, |e| v3(0.0, e.y, 0.0), mul(i.fixed_delta, k.upright_lerp_force));
    let most = evaluate(&k.horizontal_velocity, health);
    let v = body.linear_velocity();
    body.set_linear_velocity(v3(clamp(v.x, -most, most), v.y, clamp(v.z, -most, most)));
}
