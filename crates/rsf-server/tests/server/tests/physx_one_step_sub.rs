//! The submarines' side of `physx_one_step` (`subs-drive.probes.toml`): `BaseSubmarine.VehicleFixedUpdate`'s inputs and climb.

use bevy_ecs::prelude::*;

use super::physx_one_step_record::Rec;
use crate::item_physics::physx::{Scene, push};
use crate::vehicle::engine::Engine;
use rsf_vehicle::sub::Sub;

/// The rudder's recorded yaw as `PhysicalRudderAngle` reads it.
fn rudder(r: &Rec) -> f32 {
    let y = r.list("rudderDetailedColliderTransform.localEulerAngles")[1];
    if y > 180.0 { y - 360.0 } else { y }
}

/// The inputs and clocks the step reads, `late` seconds of theirs before ours.
pub fn model(s: &mut Sub, r: &Rec, late: f32) {
    (s.throttle, s.rudder, s.up_down) = (r.f("_throttle"), r.f("_rudder"), r.f("_upDown"));
    (s.oxygen, s.climb, s.rudder_angle) = (r.f("_oxygen"), r.f("targetClimbSpeed"), rudder(r));
    s.last_used = r.f("timeSinceLastUsed") - late;
}

pub fn kind(r: &Rec) -> String {
    let on = if r.flags & crate::base::flags::ON != 0 { "on" } else { "off" };
    let dry = if r.f("buoyancy.submergedFraction") < 1.0 { " part" } else { "" };
    format!("{on} gas{:+.0} rudder{:+.0} climb{:+.0}{dry}", r.f("_throttle"), r.f("_rudder"), r.f("_upDown"))
}

/// The steps with the engine on, driven: metres per second ahead and up, degrees per second of turn, millimetres of place,
/// and the largest of what the step sets itself (metres of depth among them).
#[test]
#[ignore = "needs out/botfarm/subs-drive-v1, out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_submarines_step_is_vanillas() {
    let run = super::physx_player_boat::root().join("out/botfarm/subs-drive-v1");
    for uid in [25086, 25094] {
        let all = super::physx_one_step::measured(&run, uid);
        let rows: Vec<_> = all.iter().filter(|r| r.kind.starts_with("on")).collect();
        let [ahead, up, pitch, yaw, roll, place, own] = [0, 2, 3, 4, 5, 6, 8].map(|term| super::physx_one_step_boat::median(&rows, term));
        println!("measured {uid}, {} steps: ahead {ahead}, up {up} m/s, pitch {pitch}, yaw {yaw}, roll {roll} deg/s, place {place} mm, own {own}", rows.len());
        assert!(rows.len() > 500 && ahead < 0.001 && up < 0.001 && yaw < 0.005 && place < 0.1 && own < 1e-3, "{uid}");
    }
}

/// What the step sets besides the boats' `OWN`; the tensor's difference is relative.
pub fn own_state(w: &World, e: Entity, next: &Rec) -> (f32, String) {
    let s = &w.get::<Engine>(e).unwrap().0.sub;
    let id = push::body(w, e).unwrap().id;
    let tensor = w.get_non_send::<Scene>().unwrap().world.mass_frame(id).inertia;
    let mut off = 0.0f32;
    let mut note = String::new();
    let pairs = [
        ("climb", s.climb, next.f("targetClimbSpeed")),
        ("depth", s.depth, next.f("curSubDepthY")),
        ("oxygen", s.oxygen, next.f("_oxygen")),
        ("rudder", s.rudder_angle, rudder(next)),
    ];
    for (name, ours, theirs) in pairs {
        off = off.max((ours - theirs).abs());
        note += &format!("{name} {ours}/{theirs} ");
    }
    for (ours, theirs) in tensor.iter().zip(next.list("rigidBody.inertiaTensor")) {
        off = off.max((ours / theirs - 1.0).abs());
        note += &format!("tensor {ours}/{theirs} ");
    }
    (off, note)
}
