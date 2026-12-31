//! A player rides an underwater scooter: mount and fuel RPCs on the scooter itself, then button ticks alone.

use std::sync::MutexGuard;

use bevy_ecs::prelude::{Entity, World};
use rsf_vehicle::input::button::{BACKWARD, DUCK, FORWARD, RIGHT, SPRINT};

use super::boat_afloat::{Skipper, flat, standing, turned};
use super::harness::Harness;
use super::physx_player_boat::one_scene;
use crate::math::Vec3;
use crate::vehicle::mount::{RPC_WANTS_MOUNT, mounted_on};

const SCOOTER: &str = "assets/content/vehicles/dpv/dpv.deployed.prefab";

/// A scooter in the sea at `at` and a player swimming beside it.
fn beside(at: Vec3) -> Skipper {
    let (h, scooter, lock) = launched(|_| at);
    swimmer(h, scooter, lock)
}

/// A scooter where `at` says on a new server.
pub(super) fn launched(at: impl FnOnce(&mut World) -> Vec3) -> (Harness, Entity, MutexGuard<'static, ()>) {
    let lock = one_scene();
    let log = std::env::var("RUST_LOG").unwrap_or_else(|_| "error,rsf_server::validate=debug".into());
    let _ = tracing_subscriber::fmt().with_env_filter(log).with_ansi(false).with_test_writer().try_init();
    let mut sim = super::player_water::boot_with(|c| {
        c.physx = true;
        c.determ.start_follows = true;
    });
    let w = sim.world_mut();
    let id = w.resource::<crate::truth::Prefabs>().id_of(SCOOTER).expect(SCOOTER);
    let at = at(w);
    let scooter = crate::entity::spawn::create_entity(w, id, at, Vec3::ZERO).unwrap();
    (Harness::from_sim(sim), scooter, lock)
}

/// A player in the water behind `scooter`, a second later.
pub(super) fn swimmer(h: Harness, scooter: Entity, lock: MutexGuard<'static, ()>) -> Skipper {
    let at = h.sim.world().get::<crate::entity::Transform>(scooter).unwrap().position;
    let mut s = standing(h, scooter, Vec3::new(at.x, at.y, at.z - 1.2), 0.0, lock);
    s.hold(0, 16);
    s
}

pub(super) fn mounts(s: &mut Skipper) -> bool {
    s.rpc(s.boat, RPC_WANTS_MOUNT, vec![]);
    s.hold(0, 1);
    mounted_on(s.h.sim.world(), s.boat) == Some(s.player)
}

/// How far `s` goes along its own nose over `ticks`.
pub(super) fn run(s: &mut Skipper, buttons: i32, ticks: u32) -> f32 {
    let (from, yaw) = (s.at(), s.yaw().to_radians());
    s.hold(buttons, ticks);
    let to = s.at();
    (to.x - from.x) * yaw.sin() + (to.z - from.z) * yaw.cos()
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_scooter_goes_dives_turns_and_surfaces() {
    let mut s = beside(Vec3::new(-700.0, -0.5, 0.0));
    let floats = s.at().y;
    s.refuel(100);
    assert!(mounts(&mut s), "not on the scooter");
    let ahead = run(&mut s, FORWARD, 128);
    assert!(s.on(), "engine off");
    let from = s.at();
    s.hold(FORWARD | DUCK, 128);
    let (dived, gone) = (s.at().y, flat(from, s.at()));
    let yaw = s.yaw();
    s.hold(FORWARD | RIGHT, 48);
    let turn = turned(yaw, s.yaw());
    s.hold(SPRINT, 256);
    let up = s.at().y;
    let astern = run(&mut s, BACKWARD, 128);
    println!("measured scooter: afloat {floats}, {ahead} m ahead, dived to {dived} over {gone} m, turned {turn} deg, up at {up}, {astern} m astern");
    assert!((-1.5..0.5).contains(&floats), "afloat at {floats}");
    assert!(ahead > 10.0, "{ahead} m in 8 s");
    assert!(dived < -5.0, "{dived} m after 8 s of diving");
    assert!(turn > 5.0, "turned {turn}");
    assert!(up > -1.5, "{up} m after 16 s of climbing");
    assert!(astern < -5.0, "{astern} m astern");
    assert!(crate::combat::health_port::health_fraction(s.h.sim.world(), s.player) > 0.0, "its rider died");
}
