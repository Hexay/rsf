//! `BaseSubmarine.VehicleFixedUpdate`'s part on the body: the climb with its buoyancy scale and righting torque, the
//! thrust, the rudder. Force modes are the caller's.

use rsf_unity::arr::{V3, arr, cross, magnitude, rotate, scale, vec3};
use rsf_unity::mathf::{clamp, lerp_exact as lerp, move_towards};

use crate::math::Quat;

const UP: V3 = [0.0, 1.0, 0.0];
const FORWARD: V3 = [0.0, 0.0, 1.0];

/// `BaseSubmarine`'s prefab fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubFields {
    pub engine_kw: f32,
    pub turn_power: f32,
    pub depth_change_target_speed: f32,
    pub max_rudder_angle: f32,
}

/// The Rigidbody before the step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubBody {
    pub v: V3,
    pub w: V3,
    pub rotation: Quat,
    pub mass: f32,
    pub angular_damping: f32,
}

/// The step's inputs as the getters give them, `GetSpeed` and `curSubDepthY`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SubDrive {
    pub throttle: f32,
    pub rudder: f32,
    pub up_down: f32,
    pub speed: f32,
    pub depth: f32,
    pub on: bool,
}

impl SubDrive {
    /// `IsInWater`
    pub fn in_water(&self) -> bool {
        self.depth > 0.2
    }
}

/// `targetClimbSpeed` after the step's MoveTowards: 0.7 m/s² while already going that way, else 4.
pub(crate) fn climb_target(climb: f32, to: f32, up_down: f32, dt: f32) -> f32 {
    let speeding_up = (up_down > 0.0 && to > climb && climb > 0.0) || (up_down < 0.0 && to < climb && climb < 0.0);
    move_towards(climb, to, if speeding_up { 0.7 } else { 4.0 } * dt)
}

/// `buoyancy.buoyancyScale` against rising at `v_y` where `climb` is wanted; returned is how much too fast it rises.
pub(crate) fn sink_or_float(buoyancy_scale: &mut f32, v_y: f32, climb: f32, dt: f32) -> f32 {
    let off = v_y - climb;
    let value = (f64::from(*buoyancy_scale) - f64::from(off) * 50.0 * f64::from(dt)) as f32;
    *buoyancy_scale = clamp(value, 0.01, 1.0);
    off
}

/// `targetClimbSpeed` and `buoyancy.buoyancyScale`; returned are the righting torque (Force) and the velocity change of a
/// submarine in water, none out of it.
pub fn climb(climb: &mut f32, buoyancy_scale: &mut f32, f: &SubFields, body: &SubBody, d: &SubDrive, dt: f32) -> Option<(V3, V3)> {
    if !d.in_water() {
        *buoyancy_scale = lerp(*buoyancy_scale, 0.0, dt);
        return None;
    }
    *climb = climb_target(*climb, f.depth_change_target_speed * d.up_down, d.up_down, dt);
    let off = sink_or_float(buoyancy_scale, body.v[1], *climb, dt);
    let degrees = (f64::from(magnitude(body.w)) * f64::from(57.295_78_f32) * 10.0 / 200.0) as f32;
    let ahead = rsf_unity::unity::native::angle_axis(degrees, vec3(body.w));
    let leaning = rotate([ahead.x, ahead.y, ahead.z, ahead.w], rotate(body.rotation, UP));
    let torque = scale(scale(cross(leaning, UP), 200.0), 200.0);
    Some((torque, scale(scale(UP, 0.0 - off), 0.1)))
}

/// The thrust and the rudder's torque (both Force) of a submarine that is on and in water.
pub fn thrust(f: &SubFields, body: &SubBody, d: &SubDrive) -> Option<(V3, V3)> {
    if !d.on || !d.in_water() {
        return None;
    }
    let force = scale(scale(scale(rotate(body.rotation, FORWARD), f.engine_kw), 40.0), d.throttle);
    let power = (f64::from(f.turn_power) * f64::from(body.mass) * f64::from(body.angular_damping)) as f32;
    let grip = ((f64::from(d.speed.abs()) * f64::from(0.6_f32)) as f32).min(6.0) + 4.0;
    let mut turn = (f64::from(power) * f64::from(d.rudder) * f64::from(grip)) as f32;
    if d.speed < -1.0 {
        turn *= -1.0;
    }
    Some((force, scale(rotate(body.rotation, UP), turn)))
}

/// port: BaseSubmarine.UpdatePhysicalRudder — the rudder collider's yaw, `now` its `PhysicalRudderAngle`.
pub fn physical_rudder(now: f32, max: f32, turn: f32, moving_or_on: bool, dt: f32) -> f32 {
    let to = (0.0 - turn) * max;
    let y = if moving_or_on { move_towards(now, to, 200.0 * dt) } else { to };
    let read = arr(rsf_unity::unity::euler_angles(rsf_unity::unity::euler(vec3([0.0, y, 0.0]))))[1];
    if read > 180.0 { read - 360.0 } else { read }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const DT: f32 = 0.0625;
    const SOLO: SubFields = SubFields { engine_kw: 220.0, turn_power: 0.125, depth_change_target_speed: 2.2, max_rudder_angle: 35.0 };
    const STILL: SubBody = SubBody { v: [0.0; 3], w: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], mass: 2000.0, angular_damping: 1.0 };

    fn sunk(d: SubDrive) -> SubDrive {
        SubDrive { depth: 5.0, on: true, ..d }
    }

    #[test]
    fn a_dive_sheds_buoyancy_and_pushes_down() {
        let (mut target, mut buoyancy) = (0.0, 1.0);
        let (torque, dv) = climb(&mut target, &mut buoyancy, &SOLO, &STILL, &sunk(SubDrive { up_down: -1.0, ..Default::default() }), DT).unwrap();
        assert_eq!((target, buoyancy), (-0.25, 0.218_75));
        assert_eq!(torque, [0.0; 3]);
        assert!((dv[1] + 0.025).abs() < 1e-7, "{dv:?}");
        // already on the way down: 0.7 m/s² from here
        climb(&mut target, &mut buoyancy, &SOLO, &STILL, &sunk(SubDrive { up_down: -1.0, ..Default::default() }), DT);
        assert!((target + 0.293_75).abs() < 1e-6, "{target}");
    }

    #[test]
    fn a_list_is_righted() {
        let rolled = SubBody { rotation: [0.0, 0.0, 0.087_155_74, 0.996_194_7], ..STILL };
        let (torque, _) = climb(&mut 0.0, &mut 1.0, &SOLO, &rolled, &sunk(SubDrive::default()), DT).unwrap();
        assert!(torque[2] < -6000.0, "{torque:?}");
    }

    #[test]
    fn astern_the_rudder_turns_the_other_way() {
        let d = sunk(SubDrive { throttle: 1.0, rudder: 1.0, ..Default::default() });
        let (force, ahead) = thrust(&SOLO, &STILL, &SubDrive { speed: 3.0, ..d }).unwrap();
        let (_, astern) = thrust(&SOLO, &STILL, &SubDrive { speed: -3.0, ..d }).unwrap();
        assert_eq!(force, [0.0, 0.0, 8800.0]);
        assert!((ahead[1] - 1450.0).abs() < 0.01 && astern[1] == -ahead[1], "{ahead:?} {astern:?}");
        assert_eq!(thrust(&SOLO, &STILL, &SubDrive { depth: 0.2, ..d }), None);
    }

    #[test]
    fn the_rudder_swings_over() {
        let right = physical_rudder(0.0, 35.0, 1.0, true, DT);
        assert!((right + 12.5).abs() < 1e-4, "{right}");
        assert!((physical_rudder(-34.0, 35.0, 1.0, true, DT) + 35.0).abs() < 1e-4);
    }
}
