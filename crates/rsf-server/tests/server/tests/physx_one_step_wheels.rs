//! `ModularCar` and `Bike` records of `physx_one_step_record`: their inputs and `CarPhysics` state in, our step's out.

use bevy_ecs::prelude::*;
use rsf_vehicle::Vehicle;
use rsf_vehicle::car::SeatInputs;
use rsf_vehicle::car_physics::WheelData;
use rsf_vehicle::terrain::Surface;

use super::physx_one_step_record::{Rec, float, floats};
use crate::entity::Transform;
use crate::math::Vec3;
use crate::vehicle::mount::mounted_on;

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
    let empty = if r.on("carPhysics.hasDriver") { "" } else { " empty" };
    format!("gas{:+} brake{} wheels{down}{turn}{hand}{empty}", i.throttle, i.brake)
}

/// The driver on or off, as the step had it.
pub fn seat(w: &mut World, e: Entity, player: Entity, next: &Rec) {
    let seat = crate::vehicle::base_vehicle::all_mount_points(w, e).into_iter().find(|s| s.1).unwrap().0;
    let (sits, wanted) = (mounted_on(w, seat) == Some(player), next.on("carPhysics.hasDriver"));
    if sits == wanted {
        return;
    }
    let at: Vec3 = crate::entity::bounds::world_frame(w, seat).0.into();
    if wanted {
        crate::vehicle::mount::mount_player(w, player, seat, at);
    } else {
        crate::vehicle::dismount::dismount_player_lite(w, player, seat);
        w.get_mut::<Transform>(player).unwrap().position = Vec3::new(at.x, at.y + 20.0, at.z);
    }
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
        v.car.seats = vec![(0, i)];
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

/// Per vehicle, 9 of 10 steps of the car and both bikes on the road: metres per second ahead and up, millimetres of place.
#[test]
#[ignore = "needs out/botfarm/wheels-drive-v1, out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_driven_step_on_wheels_is_vanillas() {
    let run = super::physx_player_boat::root().join("out/botfarm/wheels-drive-v1");
    let off = [24945, 24988, 24995].map(|uid| {
        let rows = super::physx_one_step::measured(&run, uid);
        let [ahead, up, pitch, place] = [0, 2, 3, 6].map(|term| {
            let mut s: Vec<f32> = rows.iter().map(|r| r.off[term].abs()).collect();
            s.sort_by(f32::total_cmp);
            s[s.len() * 9 / 10]
        });
        println!("measured {uid}, {} steps: ahead {ahead} m/s, up {up} m/s, pitch {pitch} deg/s, place {place} mm", rows.len());
        (uid, rows.len() > 100 && ahead < 0.002 && up < 0.002 && pitch < 0.3 && place < 1.0)
    });
    assert!(off.iter().all(|o| o.1), "{off:?}");
}

/// The sidecar's own body: its velocity after half of the steps, and after 9 of 10.
#[test]
#[ignore = "needs out/botfarm/sidecar-drive-v2, out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_step_of_a_sidecar_is_vanillas() {
    let rows = super::physx_one_step::measured(&super::physx_player_boat::root().join("out/botfarm/sidecar-drive-v2"), 24045);
    let mut off: Vec<f32> = rows.iter().map(|r| r.off[9]).collect();
    off.sort_by(f32::total_cmp);
    let (median, most, worst) = (off[off.len() / 2], off[off.len() * 9 / 10], off[off.len() - 1]);
    println!("measured the sidecar, {} steps: {median} m/s, {most} m/s, worst {worst} m/s", rows.len());
    // a hit at 18 m/s: 5.5 m/s off without continuous collision detection
    assert!(rows.len() > 200 && median < 0.0001 && most < 0.02 && worst < 0.5, "median {median}, 9 of 10 {most}, worst {worst} m/s");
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
