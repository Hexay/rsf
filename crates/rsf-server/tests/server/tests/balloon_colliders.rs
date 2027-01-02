//! What a balloon and an underwater scooter switch on themselves: the envelope's colliders, the trigger that kills under
//! a sinking balloon, the box of a scooter's rider.

use bevy_ecs::prelude::Entity;
use rsf_physics::{QueryFilter, v3};
use rsf_vehicle::input::button::FORWARD;

use super::boat_afloat::{Skipper, standing};
use super::harness::Harness;
use super::physx_player_boat::{boot, one_scene};
use super::scooter_drive::{launched, mounts, swimmer};
use crate::combat::health_port::is_alive;
use crate::math::Vec3;

const BALLOON: &str = "assets/prefabs/deployable/hot air balloon/hotairballoon.prefab";
/// `Vehicle Detailed` and `Vehicle World`, the envelope's two colliders.
const DETAIL: i32 = 1 << 13;
const WORLD: i32 = 1 << 15;

/// A balloon `up` over flat ground and a player at `beside` from below it.
pub(super) fn balloon(up: f32, beside: Vec3) -> Skipper {
    balloon_in(true, up, beside)
}

fn balloon_in(physx: bool, up: f32, beside: Vec3) -> Skipper {
    let lock = one_scene();
    let log = std::env::var("RUST_LOG").unwrap_or_else(|_| "error".into());
    let _ = tracing_subscriber::fmt().with_env_filter(log).with_ansi(false).with_test_writer().try_init();
    let mut sim = if physx { boot() } else { super::player_water::boot_with(|c| c.physx = false) };
    let w = sim.world_mut();
    let at = super::physx_heli::flat(w);
    let id = w.resource::<crate::truth::Prefabs>().id_of(BALLOON).expect(BALLOON);
    let balloon = crate::entity::spawn::create_entity(w, id, Vec3::new(at.x, at.y + up, at.z), Vec3::ZERO).unwrap();
    standing(Harness::from_sim(sim), balloon, Vec3::new(at.x + beside.x, at.y + beside.y, at.z + beside.z), 0.0, lock)
}

/// The player stands still for `ticks`, or until it dies.
fn lives(s: &mut Skipper, ticks: u32) {
    for _ in 0..ticks {
        if !is_alive(s.h.sim.world(), s.player) {
            return;
        }
        s.hold(0, 1);
    }
}

/// How high over `s`'s vehicle a ray from 40 m up, `behind` it, meets it on `mask`.
fn top(s: &Skipper, behind: f32, mask: i32) -> Option<f32> {
    let (at, w) = (s.at(), s.h.sim.world());
    let id = w.get::<crate::entity::Networkable>(s.boat).unwrap().id.0;
    let physics = w.resource::<crate::physics::Physics>();
    let mut hits = Vec::new();
    physics.world.raycast_all(v3(at.x, at.y + 40.0, at.z - behind), v3(0.0, -1.0, 0.0), 45.0, &QueryFilter::mask(mask), &mut hits);
    hits.iter().filter(|h| h.owner == id).map(|h| 40.0 - h.distance).reduce(f32::max)
}

fn shapes(s: &Skipper, e: Entity) -> u32 {
    let w = s.h.sim.world();
    let id = crate::item_physics::physx::push::body(w, e).expect("no body").id;
    w.get_non_send::<crate::item_physics::physx::Scene>().unwrap().world.shape_count(id)
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947, out/building/26139947 and out/physics/26139947"]
fn an_envelope_is_solid_only_while_it_holds_air() {
    let mut s = balloon(0.4, Vec3::new(2.5, 0.0, 0.0));
    s.hold(0, 20 * 16);
    let (parked, parked_shapes) = ([DETAIL, WORLD].map(|m| top(&s, 0.0, m)), shapes(&s, s.boat));
    let at = s.at();
    s.goes(Vec3::new(at.x, at.y + 0.3, at.z));
    s.hold(0, 32);
    s.refuel(100);
    s.call("EngineSwitch", vec![1]);
    s.hold(0, 32);
    let (filling, filling_shapes) = ([DETAIL, WORLD].map(|m| top(&s, 0.0, m)), shapes(&s, s.boat));
    println!("measured envelope: parked {parked:?} {parked_shapes} shapes, filling {filling:?} {filling_shapes} shapes");
    assert!(filling.iter().all(|t| t.is_some_and(|t| t > 5.0)), "no envelope while it fills");
    assert!(parked.iter().all(|t| t.is_none_or(|t| t < 5.0)), "the envelope of a parked balloon is solid");
    assert_eq!(parked_shapes + 2, filling_shapes);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947, out/building/26139947 and out/physics/26139947"]
fn a_balloon_at_rest_kills_nobody_at_its_wall() {
    // without PhysX it stays 0.4 m up, as on the downhill side of a slope; outside its parenting trigger
    let mut s = balloon_in(false, 0.4, Vec3::new(-1.7, 0.0, -0.75));
    let up = s.at().y - s.h.sim.world().get::<crate::entity::Transform>(s.player).unwrap().position.y;
    lives(&mut s, 2 * 16);
    println!("measured balloon at rest {up} m above its neighbour's feet");
    assert!((0.3..0.5).contains(&up));
    assert!(is_alive(s.h.sim.world(), s.player), "killed by a balloon at rest");
}

/// `s`'s balloon moves at `up` m/s for `ticks`, or until the player dies: the body's own velocity, no flight.
fn moves(s: &mut Skipper, up: f32, ticks: u32) {
    let id = crate::item_physics::physx::push::body(s.h.sim.world(), s.boat).expect("no body").id;
    for _ in 0..ticks {
        s.h.sim.world_mut().get_non_send_mut::<crate::item_physics::physx::Scene>().unwrap().world.set_velocity(id, [0.0, up, 0.0], [0.0; 3]);
        lives(s, 1);
    }
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947, out/building/26139947 and out/physics/26139947"]
fn a_sinking_balloon_kills_at_its_wall_only_while_it_is_full() {
    let mut s = balloon(3.0, Vec3::new(3.0, 0.0, 0.0));
    let at = s.at();
    println!("measured flat ground at {at:?}, less 3 m");
    let at_the_wall = |s: &mut Skipper| {
        let at = s.at();
        s.goes(Vec3::new(at.x - 1.7, at.y - 0.25, at.z - 0.75));
    };
    at_the_wall(&mut s);
    moves(&mut s, -0.1, 6);
    let empty = (is_alive(s.h.sim.world(), s.player), s.at().y - at.y);
    at_the_wall(&mut s);
    let (balloon, w) = (s.boat, s.h.sim.world_mut());
    assert_eq!(crate::vehicle::engine::scenario::set(w, balloon, "inflationLevel", "1"), Some(true));
    moves(&mut s, -0.1, 6);
    let full = (is_alive(s.h.sim.world(), s.player), s.at().y - at.y);
    println!("measured player at a sinking balloon's wall (alive, metres sunk): empty {empty:?}, full {full:?}");
    assert!(full.1 < empty.1 && empty.1 < 0.0, "it did not sink");
    assert_eq!((empty.0, full.0), (true, false));
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947, out/building/26139947 and out/physics/26139947"]
fn a_balloon_that_barely_rises_kills_at_its_wall() {
    let mut s = balloon(0.4, Vec3::new(3.0, 0.0, 0.0));
    s.hold(0, 20 * 16);
    let at = s.at();
    s.goes(Vec3::new(at.x - 1.7, at.y - 0.25, at.z - 0.75));
    lives(&mut s, 2 * 16);
    let at_rest = is_alive(s.h.sim.world(), s.player);
    moves(&mut s, 0.5, 8);
    let rising = is_alive(s.h.sim.world(), s.player);
    println!("measured player at a balloon's wall, alive at rest {at_rest}, rising {rising}");
    assert_eq!((at_rest, rising), (true, false));
}

/// Whether the player at the wall lives while the balloon, `inflated`, takes the poses of one recorded popping out of
/// the ground (clocks4-playerclocks-s2 29194, its neighbour unhurt), and how far up it went.
fn recorded_rise(inflated: &str) -> (bool, f32) {
    let mut s = balloon_in(false, 0.4, Vec3::new(3.0, 0.0, 0.0));
    let (at, balloon) = (s.at(), s.boat);
    s.goes(Vec3::new(at.x - 1.7, at.y - 0.25, at.z - 0.75));
    let w = s.h.sim.world_mut();
    assert_eq!(crate::vehicle::engine::scenario::set(w, balloon, "inflationLevel", inflated), Some(true));
    let net = w.get::<crate::entity::Networkable>(balloon).unwrap();
    let steps = [(0.1007, 0.124), (0.1466, 0.1474), (0.1924, 0.1498), (0.2826, 0.1476), (0.3811, 0.1389)];
    let steps = steps.map(|(t, up): (f64, f32)| serde_json::json!({ "t": t, "pos": [at.x, at.y + up, at.z], "rot": [0.0, 0.0, 0.0] }));
    let mut pins = crate::gather::pins::SpawnPins::default();
    let track = serde_json::json!([{ "uid": net.id.0, "prefab": net.prefab_id, "spawn": [at.x, at.y, at.z], "steps": steps }]);
    pins.vehicles.vehicle_tracks = serde_json::from_value(track).unwrap();
    w.insert_resource(pins);
    w.insert_resource(crate::populate::pinned::Delayed::default());
    crate::populate::pinned::start_clock(w);
    lives(&mut s, 16);
    (is_alive(s.h.sim.world(), s.player), s.at().y - at.y)
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947, out/building/26139947 and out/physics/26139947"]
fn an_empty_balloons_recorded_rise_kills_nobody() {
    let (empty, full) = (recorded_rise("0"), recorded_rise("1"));
    println!("measured recorded rise (alive, metres up): empty {empty:?}, full {full:?}");
    assert!(empty.1 > 0.1 && full.1 > 0.1, "no rise");
    assert_eq!((empty.0, full.0), (true, false));
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947, out/building/26139947 and out/physics/26139947"]
fn a_contact_pushes_a_balloon_out_of_the_ground_without_a_speed_upwards() {
    // as deep as clocks4-playerclocks-s2's 29194
    const DEEP: f32 = 0.15;
    let mut s = balloon(0.4, Vec3::new(3.0, 0.0, 0.0));
    s.hold(0, 20 * 16);
    let (rest, first) = (s.at(), s.boat);
    s.goes(Vec3::new(rest.x - 1.7, rest.y - 0.25, rest.z - 0.75));
    let w = s.h.sim.world_mut();
    let prefab = w.get::<crate::entity::Networkable>(first).unwrap().prefab_id;
    crate::entity::kill::kill(w, first);
    s.boat = crate::entity::spawn::create_entity(w, prefab, Vec3::new(rest.x, rest.y - DEEP, rest.z), Vec3::ZERO).unwrap();
    let mut steps = Vec::new();
    for _ in 0..8 {
        lives(&mut s, 1);
        let v = crate::item_physics::physx::push::motion(s.h.sim.world(), s.boat).expect("no body").0.y;
        steps.push((s.at().y - rest.y + DEEP, v));
    }
    println!("measured push out of the ground (metres risen, linearVelocity.y): {steps:?}");
    assert!(steps.iter().any(|s| s.0 > 0.1), "never pushed out");
    assert!(steps.iter().all(|s| s.1 <= 0.0), "a speed upwards");
    assert!(is_alive(s.h.sim.world(), s.player), "killed by a balloon pushed out of the ground");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_scooter_has_its_riders_box_only_under_a_rider() {
    let (h, scooter, lock) = launched(|_| Vec3::new(-700.0, -0.5, 0.0));
    let mut s = swimmer(h, scooter, lock);
    let state = |s: &Skipper| (top(s, 1.3, WORLD).is_some(), shapes(s, s.boat));
    let empty = state(&s);
    s.refuel(100);
    assert!(mounts(&mut s), "not on the scooter");
    let ridden = state(&s);
    let driven = super::scooter_drive::run(&mut s, FORWARD, 64);
    s.call("RPC_WantsDismount", vec![]);
    s.hold(0, 2);
    let left = state(&s);
    println!("measured scooter (box, shapes): empty {empty:?}, ridden {ridden:?}, left {left:?}; {driven} m ahead");
    assert_eq!((empty.0, ridden.0, left.0), (false, true, false));
    assert_eq!((empty.1 + 1, left.1 + 1), (ridden.1, ridden.1));
    assert!(driven > 5.0);
}
