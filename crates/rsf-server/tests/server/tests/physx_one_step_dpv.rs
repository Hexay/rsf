//! The underwater scooter's side of `physx_one_step` (`subs-drive.probes.toml`): `DiverPropulsionVehicle.VehicleFixedUpdate`'s
//! inputs, climb and lean.

use bevy_ecs::prelude::*;

use super::physx_one_step_record::Rec;
use crate::vehicle::engine::Engine;
use rsf_vehicle::sub::Sub;

/// The inputs and clocks the step reads, `late` seconds of theirs before ours.
pub fn model(s: &mut Sub, r: &Rec, late: f32) {
    (s.throttle, s.rudder, s.up_down) = (r.f("_throttle"), r.f("_steer"), r.f("_upDown"));
    (s.climb, s.pitch, s.roll) = (r.f("targetClimbSpeed"), r.f("targetPitch"), r.f("targetRoll"));
    s.last_used = r.f("timeSinceLastUsed") - late;
}

pub fn kind(r: &Rec) -> String {
    let on = if r.flags & crate::base::flags::ON != 0 { "on" } else { "off" };
    let dry = if r.f("buoyancy.submergedFraction") < 1.0 { " part" } else { "" };
    format!("{on} gas{:+.0} steer{:+.0} climb{:+.0}{dry}", r.f("_throttle"), r.f("_steer"), r.f("_upDown"))
}

/// What the step sets besides the boats' `OWN`: m/s, degrees, metres.
pub fn own_state(w: &World, e: Entity, next: &Rec) -> (f32, String) {
    let s = &w.get::<Engine>(e).unwrap().0.sub;
    let (mut off, mut note) = (0.0f32, String::new());
    let pairs = [
        ("climb", s.climb, "targetClimbSpeed"),
        ("pitch", s.pitch, "targetPitch"),
        ("roll", s.roll, "targetRoll"),
        ("depth", s.depth, "ourDepthInWaterY"),
    ];
    for (name, ours, theirs) in pairs {
        let theirs = next.f(theirs);
        off = off.max((ours - theirs).abs());
        note += &format!("{name} {ours}/{theirs} ");
    }
    (off, note)
}

/// The driven steps: metres per second ahead and up, degrees per second of turn, millimetres of place.
#[test]
#[ignore = "needs out/botfarm/subs-drive-v1, out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_scooters_step_is_vanillas() {
    let run = super::physx_player_boat::root().join("out/botfarm/subs-drive-v1");
    let all = super::physx_one_step::measured(&run, 25083);
    let rows: Vec<_> = all.iter().filter(|r| r.kind.starts_with("on")).collect();
    let [ahead, up, pitch, yaw, roll, place, own] = [0, 2, 3, 4, 5, 6, 8].map(|term| super::physx_one_step_boat::median(&rows, term));
    println!("measured scooter, {} steps: ahead {ahead}, up {up} m/s, pitch {pitch}, yaw {yaw}, roll {roll} deg/s, place {place} mm, own {own}", rows.len());
    assert!(rows.len() > 400 && ahead < 0.001 && up < 0.001 && pitch < 0.02 && yaw < 0.02 && roll < 0.02 && place < 0.1 && own < 1e-3);
}
