//! `DiverPropulsionVehicle.VehicleFixedUpdate`'s part on the body, in deep enough water: the climb with its buoyancy scale,
//! the righting torque towards the leaning rider's up, the thrust, the turn. Force modes are the caller's.

use rsf_unity::arr::{Q4, V3, add, arr4, cross, dot, magnitude, mul, normalized, rotate, scale, vec3};
use rsf_unity::mathf::lerp_exact as lerp;
use rsf_unity::unity::native::angle_axis;

use crate::sub::Sub;
use crate::sub_drive::{SubBody, climb_target, sink_or_float};

const RIGHT: V3 = [1.0, 0.0, 0.0];
const UP: V3 = [0.0, 1.0, 0.0];
const FORWARD: V3 = [0.0, 0.0, 1.0];

/// `DiverPropulsionVehicle`'s prefab fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DpvFields {
    pub engine_kw: f32,
    pub turn_power: f32,
    pub depth_change_target_speed: f32,
    pub min_water_depth: f32,
    pub rot_stability: f32,
    pub rot_power: f32,
    pub rot_target_change_rate: f32,
    pub vert_stability: f32,
    pub max_pitch: f32,
    pub max_roll: f32,
}

/// The step's inputs as the getters give them, and `IsOn()`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DpvDrive {
    pub throttle: f32,
    pub steer: f32,
    pub up_down: f32,
    pub on: bool,
}

/// `UpdateWaterInfo`'s `ourDepthInWaterY`, and `WaterIsDeepEnough`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DpvWater {
    pub over: f32,
    pub deep_enough: bool,
}

/// What the step adds: `force` and `torque` (Force) and `dv` (VelocityChange).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DpvForces {
    pub force: V3,
    pub torque: V3,
    pub dv: V3,
}

fn turned(degrees: f32, axis: V3) -> Q4 {
    arr4(angle_axis(degrees, vec3(axis)))
}

/// `targetClimbSpeed`, `targetPitch`, `targetRoll` and `buoyancy.buoyancyScale`, then the forces; `linear_damping` as this
/// step set it.
pub fn drive(s: &mut Sub, buoyancy_scale: &mut f32, f: &DpvFields, body: &SubBody, linear_damping: f32, d: &DpvDrive, dt: f32) -> DpvForces {
    let (right, up, forward) = (rotate(body.rotation, RIGHT), rotate(body.rotation, UP), rotate(body.rotation, FORWARD));
    let ahead = dot(body.v, forward);
    s.climb = climb_target(s.climb, f.depth_change_target_speed * d.up_down, d.up_down, dt);
    let off = sink_or_float(buoyancy_scale, body.v[1], s.climb, dt);
    let rate = dt * f.rot_target_change_rate;
    s.pitch = lerp(s.pitch, (0.0 - d.up_down) * f.max_pitch, rate);
    s.roll = lerp(s.roll, (0.0 - d.steer) * f.max_roll, rate);
    let wanted = rotate(mul(turned(s.roll, forward), turned(s.pitch, right)), UP);
    let degrees = (f64::from(magnitude(body.w)) * f64::from(57.295_78_f32) * f64::from(f.rot_stability) / f64::from(f.rot_power)) as f32;
    let leaning = rotate(turned(degrees, body.w), up);
    let mut out = DpvForces {
        force: [0.0; 3],
        torque: scale(scale(cross(leaning, wanted), f.rot_power), f.rot_power),
        dv: scale(scale(UP, 0.0 - off), f.vert_stability),
    };
    if !d.on {
        return out;
    }
    out.force = scale(forward, f.engine_kw * d.throttle);
    if ahead.abs() > 1.0 {
        let way = normalized(body.v);
        let across = dot(way, right).abs();
        let drag = f64::from(across) * (f64::from(0.08_f32) * f64::from(f.engine_kw)) * f64::from(body.mass) * f64::from(linear_damping);
        out.force = add(out.force, scale(scale(way, -1.0), drag as f32));
    }
    let power = (f64::from(f.turn_power) * f64::from(body.mass) * f64::from(body.angular_damping)) as f32;
    let grip = ((f64::from(ahead.abs()) * f64::from(0.6_f32)) as f32).min(1.0);
    let mut turn = (f64::from(power) * f64::from(d.steer) * f64::from(grip)) as f32;
    if ahead < -1.0 {
        turn *= -1.0;
    }
    out.torque = add(out.torque, scale(UP, turn));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.0625;
    const FIELDS: DpvFields = DpvFields {
        engine_kw: 35.0,
        turn_power: 2.5,
        depth_change_target_speed: 1.25,
        min_water_depth: 0.75,
        rot_stability: 1.0,
        rot_power: 10.0,
        rot_target_change_rate: 0.75,
        vert_stability: 0.1,
        max_pitch: 20.0,
        max_roll: 30.0,
    };
    const STILL: SubBody = SubBody { v: [0.0; 3], w: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], mass: 15.0, angular_damping: 1.0 };

    fn step(body: &SubBody, d: DpvDrive) -> (Sub, DpvForces) {
        let mut s = Sub::default();
        let f = drive(&mut s, &mut 1.0, &FIELDS, body, 0.325, &d, DT);
        (s, f)
    }

    #[test]
    fn a_dive_noses_down() {
        let (s, f) = step(&STILL, DpvDrive { throttle: 1.0, up_down: -1.0, on: true, ..Default::default() });
        assert_eq!((s.climb, s.pitch), (-0.25, 0.9375));
        assert_eq!(f.force, [0.0, 0.0, 35.0]);
        assert!(f.torque[0] > 0.0 && f.dv[1] < 0.0, "{f:?}");
    }

    #[test]
    fn it_turns_with_way_on_and_the_other_way_astern() {
        let d = DpvDrive { steer: 1.0, on: true, ..Default::default() };
        let yaw = |speed: f32| step(&SubBody { v: [0.0, 0.0, speed], ..STILL }, d).1.torque[1];
        assert_eq!(yaw(0.0), 0.0);
        assert!((yaw(3.0) - 37.5).abs() < 1e-3 && (yaw(-3.0) + 37.5).abs() < 1e-3);
    }

    #[test]
    fn a_sideways_slide_is_braked_and_only_with_the_engine_on() {
        let slide = SubBody { v: [2.0, 0.0, 2.0], ..STILL };
        let on = step(&slide, DpvDrive { on: true, ..Default::default() }).1;
        assert!(on.force[0] < 0.0 && on.force[2] < 0.0, "{on:?}");
        assert_eq!(step(&slide, DpvDrive::default()).1.force, [0.0; 3]);
    }
}
