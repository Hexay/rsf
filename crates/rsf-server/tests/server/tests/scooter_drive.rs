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
    crate::determinism::start::install_free(w);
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

/// `CL_UpdateCosmetics`: (steer, up/down, throttle), 0..1023 each, every 0.15 s (+-0.02) under a rider.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_scooters_rider_shows_others_how_it_steers() {
    let mut s = beside(Vec3::new(-700.0, -0.5, 0.0));
    s.refuel(100);
    let name = s.h.sim.world().resource::<crate::truth::StringPool>().get("CL_UpdateCosmetics");
    let shown = |s: &mut Skipper, buttons: i32| -> Vec<[i32; 3]> {
        let out = s.hold_seeing(buttons, 32);
        super::harness::packets(&out, 1)
            .iter()
            .filter_map(|p| match p {
                rsf_net::Packet::RpcMessage(r) if r.name_id == name => Some(i32::from_le_bytes(r.args[..4].try_into().unwrap())),
                _ => None,
            })
            .map(|v| [v >> 20, v >> 10 & 1023, v & 1023])
            .collect()
    };
    assert_eq!(shown(&mut s, 0), [[0; 3]; 0], "without a rider");
    assert!(mounts(&mut s), "not on the scooter");
    s.hold(FORWARD, 32);
    let idle = shown(&mut s, 0);
    let turning = shown(&mut s, FORWARD | RIGHT | DUCK);
    println!("measured scooter: idle {idle:?}, turning {turning:?}");
    assert!(idle.len() >= 11 && idle[1..].iter().all(|v| *v == [511; 3]));
    assert!(turning.len() >= 11 && turning[1..].iter().all(|v| *v == [1023, 0, 1023]));
}

/// One there from the start and one spawned on the running server: both have the two invokes, in `ServerInit`'s order.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_scooter_left_alone_decays() {
    use crate::entity::invoke_handler::InvokeHandler;
    const DECAY: &str = "DiverPropulsionVehicle.DPVDecay";
    let (mut h, placed, _lock) = launched(|_| Vec3::new(-700.0, -0.5, 0.0));
    let w = h.sim.world_mut();
    let id = w.resource::<crate::truth::Prefabs>().id_of(SCOOTER).expect(SCOOTER);
    let spawned = crate::entity::spawn::create_entity(w, id, Vec3::new(-720.0, -0.5, 0.0), Vec3::ZERO).unwrap();
    let queued: Vec<_> = w
        .resource::<InvokeHandler>()
        .queued()
        .iter()
        .filter(|a| a.key.sender.entity() == Some(spawned) && a.key.method.starts_with("DiverPropulsionVehicle."))
        .map(|a| (a.key.method, a.initial, a.repeat, a.random))
        .collect();
    println!("measured scooter: queued {queued:?}");
    assert_eq!(queued.len(), 2, "{queued:?}");
    assert_eq!(queued[0], ("DiverPropulsionVehicle.SendClientUpdate", 0.0, 0.15, 0.02));
    assert!((queued[1].0, queued[1].2, queued[1].3) == (DECAY, 60.0, 6.0) && (30.0..=60.0).contains(&queued[1].1), "{queued:?}");
    assert!(w.resource::<InvokeHandler>().is_invoking(placed, DECAY), "the one there from the start");
    let health = |w: &World| crate::combat::state::health(w, spawned);
    let full = health(w);
    assert!(crate::vehicle::decay::run_method(w, spawned, DECAY));
    assert_eq!(health(w), full, "within the start delay");
    w.get_mut::<crate::vehicle::engine::Engine>(spawned).unwrap().0.sub.last_used = -1.0e6;
    assert!(crate::vehicle::decay::run_method(w, spawned, DECAY));
    println!("measured scooter: {full} health, {} after a run", health(w));
    assert!(health(w) < full);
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
