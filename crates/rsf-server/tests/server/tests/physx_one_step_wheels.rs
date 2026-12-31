//! `ModularCar` and `Bike` records of `physx_one_step_record`: their inputs and `CarPhysics` state in, our step's out.

use rsf_vehicle::Vehicle;
use rsf_vehicle::car::SeatInputs;
use rsf_vehicle::car_physics::WheelData;
use rsf_vehicle::terrain::Surface;

use super::physx_one_step_record::{Rec, float, floats};

const SURFACES: [Surface; 6] = [Surface::Default, Surface::Road, Surface::Snow, Surface::Ice, Surface::Sand, Surface::Frictionless];

fn inputs(r: &Rec) -> SeatInputs {
    if r.is("Bike") {
        return SeatInputs { steer: r.f("SteerInput"), throttle: r.f("ThrottleInput"), brake: r.f("BrakeInput"), ..Default::default() };
    }
    let one = |name: &str| r.v[format!("this.driverSeatInputs.vals.*.{name}")].get(0);
    let on = |name: &str| one(name).is_some_and(|x| *x == true);
    let of = |name: &str| one(name).map_or(0.0, float);
    SeatInputs { steer: of("steerInput"), steer_mod: on("steerMod"), throttle: of("throttleInput"), brake: of("brakeInput"), handbrake: on("handbrakeInput") }
}

pub fn kind(r: &Rec) -> String {
    let i = inputs(r);
    let down = r.v["this.carPhysics.wheelData.*.isGrounded"].as_array().unwrap().iter().filter(|x| **x == true).count();
    let (turn, hand) = (if i.steer == 0.0 { "" } else { " turn" }, if i.handbrake || r.burnout() { " hand" } else { "" });
    let empty = if *r.v.get("this.carPhysics.hasDriver").unwrap() == true { "" } else { " empty" };
    format!("gas{:+} brake{} wheels{down}{turn}{hand}{empty}", i.throttle, i.brake)
}

/// The step's inputs and `CarPhysics` fields into our model.
pub fn model(r: &Rec, v: &mut Vehicle) {
    let i = inputs(r);
    if r.is("Bike") {
        (v.ride.throttle, v.ride.brake, v.ride.steer) = (i.throttle, i.brake, i.steer);
        (v.ride.burnout, v.ride.sprint_left) = (r.burnout(), r.f("SprintPercentRemaining"));
        let s = &mut v.ride.stab;
        (s.prev_pitch_stab_error, s.prev_roll_stab_error, s.prev_roll_stab_roll) = (r.f("prevPitchStabError"), r.f("prevRollStabError"), r.f("prevRollStabRoll"));
    } else {
        v.car.seats.iter_mut().for_each(|s| s.1 = i);
    }
    v.terrain.surface = SURFACES[r.v["this.serverTerrainHandler.OnSurface"].as_u64().unwrap() as usize];
    v.terrain.grounded = r.on("serverTerrainHandler.IsGrounded");
    let Some(st) = &mut v.car.physics else { return };
    (st.steer_angle, st.steer_lerp_speed) = (r.f("carPhysics.SteerAngle"), r.f("carPhysics.steerLerpSpeed"));
    (st.drive_wheel_velocity, st.drive_wheel_slip) = (r.f("carPhysics.DriveWheelVelocity"), r.f("carPhysics.DriveWheelSlip"));
    (st.speed_angle, st.slow_speed_exit_flag) = (r.f("carPhysics.speedAngle"), r.on("carPhysics.slowSpeedExitFlag"));
    (st.has_driver, st.last_moving_time) = (r.on("carPhysics.hasDriver"), st.last_moving_time.max(r.time));
    for (i, w) in st.wheels.iter_mut().enumerate() {
        wheel(r, i, w);
    }
}

fn wheel(r: &Rec, i: usize, w: &mut WheelData) {
    let on = |name: &str| *r.wheel(name, i) == true;
    (w.is_grounded, w.is_braking, w.has_throttle_input, w.is_handbrake_locked) = (on("isGrounded"), on("isBraking"), on("hasThrottleInput"), on("isHandbrakeLocked"));
    (w.downforce, w.force_distance) = (float(r.wheel("downforce", i)), float(r.wheel("forceDistance", i)));
    (w.angular_velocity, w.handbrake_grip_current) = (float(r.wheel("angularVelocity", i)), float(r.wheel("handbrakeGripCurrent", i)));
    (w.tyre_force, w.tyre_slip) = (floats(r.wheel("tyreForce", i)), floats(r.wheel("tyreSlip", i)));
    (w.local_rig_force, w.local_velocity) = (floats(r.wheel("localRigForce", i)), floats(r.wheel("localVelocity", i)));
    w.origin = floats(r.wheel("origin", i));
}

/// Our model after the step against the record: the largest difference in a tyre's force, and the fields, ours/theirs.
pub fn own_state(r: &Rec, v: &Vehicle) -> (f32, String) {
    let Some(st) = &v.car.physics else { return (0.0, String::new()) };
    let c = &v.car.body;
    let mut off = 0.0f32;
    let mut note = format!(
        "flags {:x}/{:x} mass {}/{} com {:?}/{:?} surface {:?}/{} steer {:.4}/{:.4} drive {:.4}/{:.4} slip {:.4}/{:.4} stab {:?}",
        v.flags, r.flags, c.mass, r.f("rigidBody.mass"), [c.cmass.p.x, c.cmass.p.y, c.cmass.p.z], floats::<3>(&r.v["this.rigidBody.centerOfMass"]),
        v.terrain.surface, r.v["this.serverTerrainHandler.OnSurface"], st.steer_angle, r.f("carPhysics.SteerAngle"),
        st.drive_wheel_velocity, r.f("carPhysics.DriveWheelVelocity"), st.drive_wheel_slip, r.f("carPhysics.DriveWheelSlip"), v.ride.stab
    );
    if r.is("Bike") {
        note += &format!(" theirs {} {} {}", r.f("prevPitchStabError"), r.f("prevRollStabError"), r.f("prevRollStabRoll"));
    }
    for (i, w) in st.wheels.iter().enumerate() {
        let (force, slip) = (floats::<2>(r.wheel("tyreForce", i)), floats::<2>(r.wheel("tyreSlip", i)));
        off = off.max((w.tyre_force[0] - force[0]).abs()).max((w.tyre_force[1] - force[1]).abs());
        note += &format!(
            " | {i} {}/{} down {:.1}/{:.1} at {:.4}/{:.4} force {:.1},{:.1}/{:.1},{:.1} slip {:.4},{:.4}/{:.4},{:.4} spin {:.3}/{:.3} v {:.4?}/{:.4?} normal {:.4?}/{:.4?}",
            w.is_grounded, r.wheel("isGrounded", i), w.downforce, float(r.wheel("downforce", i)), w.force_distance, float(r.wheel("forceDistance", i)),
            w.tyre_force[0], w.tyre_force[1], force[0], force[1], w.tyre_slip[0], w.tyre_slip[1], slip[0], slip[1],
            w.angular_velocity, float(r.wheel("angularVelocity", i)), w.local_velocity, floats::<2>(r.wheel("localVelocity", i)),
            w.hit.normal, floats::<3>(r.wheel("hit.normal", i))
        );
    }
    (off, note)
}
