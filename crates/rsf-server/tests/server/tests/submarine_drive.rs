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

/// Whether a player boarding at the stern, by the passenger's seat, drives.
fn boards_at_the_stern(restrained: bool) -> bool {
    use crate::entity::player_flags::pf::IS_RESTRAINED;
    let mut s = alongside(DUO, 16);
    let at = s.at();
    s.goes(Vec3::new(at.x + 2.2, at.y, at.z - 2.0));
    crate::entity::sash::set_player_flag(s.h.sim.world_mut(), s.player, IS_RESTRAINED, restrained);
    s.mount();
    crate::vehicle::has_driver(s.h.sim.world_mut(), s.boat)
}

/// `BaseSubmarine.AttemptMount`: `mountPoints[0]` with nobody driving, wherever the player stands.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn the_first_aboard_a_duo_drives() {
    assert!(boards_at_the_stern(false));
}

/// `BaseVehicle.GetIdealMountPoint` passes over a driver's seat for a restrained player.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_restrained_player_never_drives() {
    assert!(!boards_at_the_stern(true));
    let mut s = alongside(super::boat_afloat::ROWBOAT, 16);
    crate::entity::sash::set_player_flag(s.h.sim.world_mut(), s.player, crate::entity::player_flags::pf::IS_RESTRAINED, true);
    s.mount();
    assert!(!crate::vehicle::has_driver(s.h.sim.world_mut(), s.boat), "drives the rowboat");
}

/// Runs a solo submarine at full speed into a stone wall, after `down` ticks of diving: its health lost, and the
/// effects above and under water its driver got.
fn into_a_wall(down: u32) -> (f32, usize, usize) {
    use super::harness::packets;
    const WALL: &str = "assets/prefabs/building/wall.external.high.stone/wall.external.high.stone.prefab";
    const EFFECTS: &str = "assets/content/vehicles/submarine/effects/submarine collision effect";
    let mut s = aboard(SOLO);
    s.hold(FORWARD | DUCK, down);
    let (at, deep, full) = (s.at(), depth(&mut s), crate::combat::state::health(s.h.sim.world(), s.boat));
    let w = s.h.sim.world_mut();
    let wall = w.resource::<crate::truth::Prefabs>().id_of(WALL).expect(WALL);
    crate::entity::spawn::create_entity(w, wall, Vec3::new(at.x, at.y - 3.0, at.z + 25.0), Vec3::ZERO).unwrap();
    let out = s.hold_seeing(FORWARD, 192);
    let played = |place: &str| {
        let fx = s.h.sim.world().resource::<crate::truth::StringPool>().get(&format!("{EFFECTS} {place}.prefab"));
        packets(&out, 1).iter().filter(|p| matches!(p, rsf_net::Packet::Effect(e) if fx != 0 && e.0.pooledstringid == fx)).count()
    };
    let (above, under) = (played("abovewater"), played("underwater"));
    let lost = full - crate::combat::state::health(s.h.sim.world(), s.boat);
    println!("measured submarine into a wall {deep} m deep: {} m ahead, lost {lost} of {full}, effects {above} above, {under} under", s.at().z - at.z);
    (lost, above, under)
}

/// `BaseSubmarine.GetCollisionFX`
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_submarine_hitting_a_wall_plays_the_effect_of_its_depth() {
    let (lost, above, under) = into_a_wall(0);
    assert!(lost > 0.0 && above > 0 && under == 0, "afloat: lost {lost}, {above} above, {under} under");
    let (lost, above, under) = into_a_wall(160);
    assert!(lost > 0.0 && above == 0 && under > 0, "dived: lost {lost}, {above} above, {under} under");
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
