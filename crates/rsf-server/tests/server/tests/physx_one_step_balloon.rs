//! The hot air balloon's side of `physx_one_step` (`subs-drive.probes.toml`): `HotAirBalloon.FixedUpdate`'s own state.

use bevy_ecs::prelude::*;
use rsf_physics::quat;

use super::physx_one_step::Row;
use super::physx_one_step_record::Rec;
use crate::entity::Transform;
use crate::item_physics::physx::{Scene, push};
use crate::math::Vec3;
use crate::vehicle::balloon_ground::Grounded;
use crate::vehicle::engine::Engine;

pub fn put(w: &mut World, e: Entity, r: &Rec, next: &Rec) {
    let late = r.time - (crate::clocks::fixed::fixed_time(w) + 0.0625);
    crate::combat::hurt::set_health(w, e, r.f("_health"));
    // `UpdateIsGrounded` may run between the two steps
    w.entity_mut(e).insert(Grounded(next.on("grounded")));
    let b = &mut w.get_mut::<Engine>(e).unwrap().0.balloon;
    (b.inflation, b.buoyancy, b.avg_terrain) = (r.f("inflationLevel"), r.f("currentBuoyancy"), r.f("avgTerrainHeight"));
    b.last_blast = r.f("sinceLastBlast") - late;
    b.wind = r.list("currentWindVec").try_into().unwrap();
    let (p, q) = (r.position, r.rotation);
    if let Some(mut t) = w.get_mut::<Transform>(e) {
        t.position = Vec3::new(p[0], p[1], p[2]);
        t.rotation = rsf_unity::rot::euler_angles(quat(q[0], q[1], q[2], q[3])).into();
    }
    let body = push::body(w, e).expect("not in the scene");
    push::wake(w, e, &body);
    let mut s = w.get_non_send_mut::<Scene>().unwrap();
    s.world.set_body_pose(body.id, [p[0], p[1], p[2], q[0], q[1], q[2], q[3]], true);
    s.world.set_velocity(body.id, r.velocity, r.spin);
}

pub fn kind(r: &Rec) -> String {
    let on = if r.flags & crate::base::flags::ON != 0 { "on" } else { "off" };
    let full = if r.f("inflationLevel") >= 1.0 { "full" } else { "slack" };
    format!("{on} {full}{}", if r.on("grounded") { "" } else { " aloft" })
}

pub fn own_state(w: &World, e: Entity, next: &Rec) -> (f32, String) {
    let b = &w.get::<Engine>(e).unwrap().0.balloon;
    let wind = next.list("currentWindVec");
    let pairs = [
        ("inflation", b.inflation, next.f("inflationLevel")),
        ("buoyancy", b.buoyancy, next.f("currentBuoyancy")),
        ("terrain", b.avg_terrain, next.f("avgTerrainHeight")),
        ("wind x", b.wind[0], wind[0]),
        ("wind z", b.wind[2], wind[2]),
    ];
    let mut off = 0.0f32;
    let mut note = String::new();
    for (name, ours, theirs) in pairs {
        off = off.max((ours - theirs).abs());
        note += &format!("{name} {ours}/{theirs} ");
    }
    (off, note)
}

/// The steps aloft: metres per second ahead, aside and up, degrees per second of turn, millimetres of place, `own_state`.
#[test]
#[ignore = "needs out/botfarm/subs-drive-v1, out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_balloons_step_is_vanillas() {
    let run = super::physx_player_boat::root().join("out/botfarm/subs-drive-v1");
    let all = super::physx_one_step::measured(&run, 25077);
    let rows: Vec<&Row> = all.iter().filter(|r| r.kind.ends_with("aloft")).collect();
    let [ahead, side, up, pitch, place, own] = [0, 1, 2, 3, 6, 8].map(|term| super::physx_one_step_boat::median(&rows, term));
    println!("measured balloon, {} steps: ahead {ahead}, side {side}, up {up} m/s, pitch {pitch} deg/s, place {place} mm, own {own}", rows.len());
    assert!(rows.len() > 900 && ahead < 0.001 && side < 0.001 && up < 0.001 && pitch < 0.005 && place < 0.1 && own < 1e-2);
}
