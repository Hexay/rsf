//! What `RidableHorse.MovementsUpdate` asks of its Rigidbody and WheelCollider, on a horse the PhysX scene simulates.
//! Water: `horse_water`; damage: `horse_harm`. TODO(exact): float widths of the scalar expressions;
//! sliding's `RagdollHorse` / `RagdollAllRiders`.

use rsf_unity::arr::{self, V3};
use rsf_unity::mathf::{inverse_lerp, lerp};
use rsf_unity::unity::native::{look_rotation, slerp};

use crate::Vehicle;
use crate::horse::Horse;

/// The prefab's `(accelerationForce, brakingForce, turnSpeed)` by gait.
const FORCES: [(f32, f32, f32); 4] = [(5000.0, 2000.0, 75.0), (6000.0, 3500.0, 75.0), (6000.0, 3500.0, 75.0), (6000.0, 3500.0, 50.0)];
const REVERSE_FORCE: f32 = 5000.0;
const REVERSE_FACTOR: f32 = 0.6;
const ROAD_BONUS: f32 = 1.0;
/// `towingMaxSpeedBoost`, `towingAccelerationBoost`
const TOWING_SPEED: f32 = 1.2;
const TOWING_ACCELERATION: f32 = 1.6;
const GRAVITY: f32 = 25.0;
const WATER_GRAVITY: f32 = 1.0;
const ALIGN_SPEED: f32 = 50.0;
const SLIDE_ANGLE: f32 = 46.0;
const SLIDE_ANGLE_FORCED: f32 = 50.0;
const SLIDE_VARIATION: f32 = 2.5;
const RECOVER_ANGLE: f32 = 24.0;
const SLOPE_ANGLES: (f32, f32) = (10.0, 40.0);
const TURN_RESPONSE: f32 = 3.5;
const UP: V3 = [0.0, 1.0, 0.0];
const TURN_CURVE: [[f32; 4]; 2] = [[0.0, 1.0, 0.0, 0.0], [1.0, 0.9, -0.272_283_08, -0.272_283_08]];
const SLOPE_CURVE: [[f32; 4]; 2] = [[0.0, 1.0, -0.007_697_514, -0.007_697_514], [0.999_023_44, 0.25, -2.167_263_5, -2.167_263_5]];

/// The simulated body before the step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rig {
    pub mass: f32,
    pub velocity: V3,
    pub angular_velocity: V3,
    pub forward: V3,
    pub up: V3,
    /// `rigidBody.rotation`, xyzw
    pub rotation: [f32; 4],
    /// `groundSampleOffsets`' normals, up for a miss
    pub normals: [V3; 5],
    /// `baseDrag`, `baseAngularDrag`
    pub damping: (f32, f32),
    /// `centreOfMassTransform.position.y`
    pub centre_y: f32,
}

/// `RidableHorse`'s movement fields only a simulated body moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Run {
    pub averaged_up: V3,
    pub target_up: V3,
    pub ground_angle: f32,
    pub sliding_time: f32,
    pub skidding: bool,
    pub air_time: f32,
    pub last_y_velocity: f32,
    /// `damageSinceLastTick`: only ever holds the horse itself; 0 without a hit
    pub collision: f32,
    pub water: crate::horse_water::Water,
}

impl Default for Run {
    fn default() -> Self {
        let water = Default::default();
        Self { averaged_up: UP, target_up: UP, ground_angle: 0.0, sliding_time: 0.0, skidding: false, air_time: 0.0, last_y_velocity: 0.0, collision: 0.0, water }
    }
}

/// One step's calls, applied in field order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Drive {
    pub rotation: Option<[f32; 4]>,
    pub velocity: Option<V3>,
    pub angular_velocity: Option<V3>,
    /// ForceMode.Force
    pub forces: Vec<V3>,
    /// ForceMode.Acceleration
    pub accelerations: Vec<V3>,
    /// `AddRelativeTorque(0, y, 0, Acceleration)`
    pub turn: Option<f32>,
    /// `wheelCollider.motorTorque`, `brakeTorque`
    pub motor: Option<f32>,
    pub brake: Option<f32>,
    /// `SetWheelStiffness(forward, sideways)`
    pub stiffness: Option<(f32, f32)>,
    pub sliding: Option<bool>,
    pub swimming: Option<bool>,
    pub wading: Option<bool>,
    /// `rigidBody.linearDamping`, `angularDamping`
    pub damping: Option<(f32, f32)>,
    pub skid: bool,
}

fn scale(v: V3, s: f32) -> V3 {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// port: RidableHorse.GetCurrentMaxSpeed() — only the gallop scales by equipment and breed.
fn max_speed(h: &Horse) -> f32 {
    let mut most = crate::horse::current_gait(h).1;
    if h.gait == crate::horse::GALLOP {
        most = (most + if h.on_ideal { ROAD_BONUS } else { 0.0 } + h.equipment_speed_mod + h.gallop_mod) * h.breed_speed();
    }
    if h.towing { most * TOWING_SPEED } else { most }
}

/// port: RidableHorse.GetCurrentAcceleration
fn acceleration(h: &Horse) -> f32 {
    let force = FORCES[usize::from(h.gait)].0;
    if h.towing { force * TOWING_ACCELERATION } else { force }
}

/// The rest of RidableHorse.UpdateGroundNormal: `averagedUp`, `targetUp`, `groundAngle`.
pub fn ground_normal(h: &mut Horse, rig: &Rig, dt: f32) {
    let r = &mut h.run;
    let sum = rig.normals.iter().fold([0.0; 3], |s, &n| add(s, n));
    let mean = arr::normalized(scale(sum, 1.0 / 5.0));
    let mut rhs = add(rig.normals.iter().fold(r.averaged_up, |s, &n| add(s, n)), UP);
    rhs = arr::normalized([rhs[0] / 6.0, rhs[1] / 6.0, rhs[2] / 6.0]);
    if h.normal_variation < 10.0 || arr::dot(r.target_up, rhs) < 0.99 {
        r.target_up = rhs;
    }
    r.averaged_up = arr::lerp(r.averaged_up, r.target_up, dt * ALIGN_SPEED);
    r.ground_angle = arr::angle(mean, UP);
}

/// port: RidableHorse.AlignWithNormal(Vector3,Boolean) — `force` false.
pub(crate) fn align(rig: &Rig,normal: V3, dt: f32) -> [f32; 4] {
    let mut v = arr::normalized(arr::project_on_plane(rig.forward, arr::normalized(normal)));
    if arr::sqr_magnitude(v) < 9.999_999_4e-11 {
        v = rig.forward;
    }
    let to = look_rotation(arr::vec3(v), arr::vec3(UP));
    arr::arr4(slerp(arr::quat4(rig.rotation), to, 5.0 * dt))
}

/// port: RidableHorse.Brake(Single)
fn brake(d: &mut Drive, h: &Horse, rig: &Rig, multiplier: f32) {
    d.forces.push(scale(scale(arr::normalized(scale(rig.velocity, -1.0)), FORCES[usize::from(h.gait)].1), multiplier));
}

/// Its grounded branch up to the rider's keys: `AlignWithNormal`, sliding, sideways grip, skidding.
pub fn hold(d: &mut Drive, v: &mut Vehicle, rig: &Rig, sliding: bool, dt: f32) {
    let swims = crate::horse_move::swimming(v);
    let h = &mut v.horse;
    h.run.air_time = 0.0;
    let speed = arr::magnitude(rig.velocity);
    if speed > 0.5 && !swims {
        d.forces.push(scale(scale(scale(rig.up, -1.0), speed), 20.0));
    }
    d.rotation = Some(align(rig, h.run.averaged_up, dt));
    let (angle, back) = (h.run.ground_angle, arr::dot(rig.velocity, scale(rig.forward, -1.0)));
    let starts = !sliding && angle > SLIDE_ANGLE && h.normal_variation < SLIDE_VARIATION;
    let mut now_sliding = sliding;
    // port: RidableHorse.ShouldSlide()
    if starts || angle > SLIDE_ANGLE_FORCED || back > 4.0 {
        d.stiffness = Some((0.1, 0.0));
        now_sliding = true;
    }
    if now_sliding {
        if (angle < RECOVER_ANGLE && speed < 7.0) || (speed < 1.0 && h.run.sliding_time > dt * 10.0) {
            d.stiffness = Some((1.0, 1.0));
            now_sliding = false;
            h.run.sliding_time = 0.0;
        }
        h.run.sliding_time += dt;
    }
    d.sliding = (now_sliding != sliding).then_some(now_sliding);
    let sideways = sub(rig.velocity, arr::project(rig.velocity, rig.forward));
    if arr::magnitude(sideways) > 1.0 {
        let grip = scale(scale(sideways, -1.0), if h.run.skidding { 1.0 } else { 3.0 });
        d.forces.push(scale(grip, rig.mass));
    }
    let frac = crate::math::clamp01(speed / h.top_speed());
    if frac > 0.9 && h.duck_down && !h.run.skidding && h.run.water.factor < 0.1 && angle < 10.0 {
        h.run.skidding = true;
        d.stiffness = Some((0.1, 0.3));
        d.skid = true;
    }
    if h.run.skidding {
        d.stiffness = Some((0.0, 0.0));
        brake(d, h, rig, 1.25);
        if frac <= 0.01 || arr::dot(rig.forward, arr::normalized(rig.velocity)) < 0.2 {
            h.run.skidding = false;
        }
    } else if !now_sliding {
        d.stiffness = Some((1.0, 1.0));
    }
}

/// The rider's keys: gas, reverse, brake, turn and the handbrake of a horse left alone; `swims`: `IsSwimming` before the
/// step's water check.
pub fn keys(d: &mut Drive, h: &Horse, rig: &Rig, swims: bool, (sliding, stopped, mounted, leading): (bool, bool, bool, bool)) {
    let (speed, r) = (arr::magnitude(rig.velocity), &h.run);
    let along = arr::dot(rig.velocity, rig.forward);
    let mut velocity = rig.velocity;
    if !h.standing && !sliding && !r.skidding {
        if h.duck_down && !stopped {
            brake(d, h, rig, if h.gait <= 1 { 0.15 } else { 1.0 });
        }
        if h.throttle != 0.0 && !h.duck_down {
            d.motor = Some(1e-5 * h.throttle.signum());
            if h.throttle < 0.0 {
                if along < -0.1 || stopped {
                    let most = max_speed(h) * REVERSE_FACTOR;
                    let left = (most - speed).max(0.0);
                    d.forces.push(scale(scale(rig.forward, -1.0), REVERSE_FORCE * (left / most)));
                } else {
                    brake(d, h, rig, 1.0);
                }
            } else {
                gallop(d, h, rig, speed);
            }
        } else if arr::sqr_magnitude(velocity) < 0.1 * 0.1 {
            velocity = [0.0; 3];
            d.velocity = Some(velocity);
        } else {
            let drag = rig.mass * if mounted { 1.1 } else { 3.0 };
            d.forces.push(scale(scale(arr::normalized(rig.velocity), -1.0), drag));
        }
    }
    let frac = crate::math::clamp01(speed / h.top_speed());
    if !h.standing && !sliding {
        // port: RidableHorse.GetTurnSpeed()
        let mut turn = FORCES[usize::from(h.gait)].2 * if d.swimming.unwrap_or(swims) { 0.8 } else if along < -0.1 { 0.7 } else { 1.0 };
        if h.duck_down && h.gait < 2 {
            turn *= 1.5;
        }
        let wanted = (h.steer + h.avoid_steer as f32) * turn * (std::f32::consts::PI / 180.0); // as-ok: -1, 0 or 1
        d.turn = Some((wanted - rig.angular_velocity[1]) * TURN_RESPONSE * rsf_farm::curve::evaluate(&TURN_CURVE, frac));
    }
    if (h.throttle.abs() <= 0.0 && arr::magnitude(velocity) < 2.5 && r.ground_angle < SLOPE_ANGLES.1 && !swims && !sliding) || (leading && speed > 6.0) {
        // port: RidableHorse.ApplyHandBrake()
        let down = arr::project_on_plane([0.0, -1.0, 0.0], r.averaged_up);
        d.forces.push(scale(scale(scale(down, -1.0), rig.mass), 10.0));
        (d.motor, d.brake) = (Some(0.0), Some(10000.0));
    } else {
        d.brake = Some(0.0);
    }
}

fn gallop(d: &mut Drive, h: &Horse, rig: &Rig, speed: f32) {
    let (most, push) = (max_speed(h), acceleration(h));
    if speed < most {
        let mut force = scale(rig.forward, push);
        if h.gait != 0 || h.towing {
            let slope = rsf_farm::curve::evaluate(&SLOPE_CURVE, inverse_lerp(SLOPE_ANGLES.0, SLOPE_ANGLES.1, h.run.ground_angle));
            force = scale(force, if h.towing { slope + 1.0 } else { slope });
        }
        d.forces.push(force);
    } else {
        d.forces.push(scale(arr::normalized(sub(scale(rig.forward, most), rig.velocity)), push * 0.2));
    }
}

/// Its airborne branch.
pub fn fall(d: &mut Drive, h: &mut Horse, rig: &Rig, dt: f32) {
    h.run.air_time += dt;
    d.forces.push(scale([0.0, -1.0, 0.0], rig.mass * if h.run.water.factor != 0.0 { WATER_GRAVITY } else { GRAVITY }));
}

/// What closes every step: the limit on walking backwards and the end of a turn.
pub fn finish(d: &mut Drive, h: &mut Horse, rig: &Rig) {
    let velocity = d.velocity.unwrap_or(rig.velocity);
    h.run.last_y_velocity = velocity[1];
    let along = arr::dot(velocity, rig.forward);
    if along <= -1.3 {
        let k = lerp(1.0, 0.2, inverse_lerp(10.0, 40.0, h.run.ground_angle));
        d.accelerations.push(scale(scale(rig.forward, -1.3 - along), k));
    }
    if h.steer.abs() == 0.0 && arr::magnitude(rig.angular_velocity) < 0.2 {
        d.angular_velocity = Some([0.0; 3]);
    }
}
