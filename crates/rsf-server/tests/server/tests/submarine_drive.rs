//! A player drives a submarine: mount and fuel RPCs, then button ticks alone.

use rsf_vehicle::input::button::{BACKWARD, DUCK, FORWARD, LEFT, SPRINT};

use super::boat_afloat::{Skipper, alongside, flat, turned};
use crate::item_physics::physx::sub_drive;
use crate::math::Vec3;

const SOLO: &str = "assets/content/vehicles/submarine/submarinesolo.entity.prefab";
const DUO: &str = "assets/content/vehicles/submarine/submarineduo.entity.prefab";

fn aboard(path: &str) -> Skipper {
    let mut s = alongside(path, 16);
    // swimming beside the hull: a player inside it doesn't see it
    let at = s.at();
    s.goes(Vec3::new(at.x + 2.2, at.y, at.z));
    s.mount();
    s.refuel(100);
    s
}

fn depth(s: &mut Skipper) -> f32 {
    sub_drive::depth(s.h.sim.world_mut(), s.boat).unwrap()
}

/// How far `s` goes along its own nose over `ticks`.
fn run(s: &mut Skipper, buttons: i32, ticks: u32) -> f32 {
    let (from, yaw) = (s.at(), s.yaw().to_radians());
    s.hold(buttons, ticks);
    let to = s.at();
    (to.x - from.x) * yaw.sin() + (to.z - from.z) * yaw.cos()
}

fn drives(path: &str) {
    let mut s = aboard(path);
    let floats = depth(&mut s);
    let ahead = run(&mut s, FORWARD, 128);
    assert!(s.on(), "{path}: engine off");
    let (yaw, from) = (s.yaw(), s.at());
    s.hold(FORWARD | DUCK, 160);
    let (dived, gone) = (depth(&mut s), flat(from, s.at()));
    s.hold(FORWARD | LEFT, 64);
    let turn = turned(yaw, s.yaw());
    let held = depth(&mut s);
    s.hold(SPRINT, 320);
    let up = depth(&mut s);
    let astern = run(&mut s, BACKWARD, 128);
    let health = crate::combat::health_port::health_fraction(s.h.sim.world(), s.player);
    println!("measured {path}: afloat {floats}, {ahead} m ahead, dived to {dived} over {gone} m, turned {turn} deg at {held}, up at {up}, {astern} m astern");
    assert!(health > 0.0, "{path}: its rider drowned inside");
    assert!((0.2..1.5).contains(&floats), "{path}: afloat at {floats}");
    assert!(ahead > 10.0, "{path}: {ahead} m in 8 s");
    assert!(dived > 8.0, "{path}: {dived} m deep after 10 s");
    assert!(turn > 5.0, "{path}: turned {turn}");
    assert!((held - dived).abs() < 2.0, "{path}: {dived} m deep, then {held} m with neither key");
    assert!(up < 1.5, "{path}: {up} m deep after 20 s of climbing");
    assert!(astern < -4.0, "{path}: {astern} m astern");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_solo_submarine_dives_turns_and_surfaces() {
    drives(SOLO);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_duo_submarine_dives_turns_and_surfaces() {
    drives(DUO);
}
