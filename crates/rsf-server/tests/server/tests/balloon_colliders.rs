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
use crate::vehicle::engine::Engine;

const BALLOON: &str = "assets/prefabs/deployable/hot air balloon/hotairballoon.prefab";
/// `Vehicle Detailed` and `Vehicle World`, the envelope's two colliders.
const DETAIL: i32 = 1 << 13;
const WORLD: i32 = 1 << 15;

/// A balloon `up` over flat ground and a player at `beside` from below it.
fn balloon(up: f32, beside: Vec3) -> Skipper {
    let lock = one_scene();
    let mut sim = boot();
    let w = sim.world_mut();
    let at = super::physx_heli::flat(w);
    let id = w.resource::<crate::truth::Prefabs>().id_of(BALLOON).expect(BALLOON);
    let balloon = crate::entity::spawn::create_entity(w, id, Vec3::new(at.x, at.y + up, at.z), Vec3::ZERO).unwrap();
    standing(Harness::from_sim(sim), balloon, Vec3::new(at.x + beside.x, at.y + beside.y, at.z + beside.z), 0.0, lock)
}

/// The player stands still for `ticks`, or until it dies (its entity goes).
fn lives(s: &mut Skipper, ticks: u32) {
    for _ in 0..ticks {
        if s.h.sim.world().get::<crate::entity::Transform>(s.player).is_none() {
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
fn a_parked_balloon_kills_nobody_and_a_sinking_one_does() {
    let mut s = balloon(0.4, Vec3::new(3.0, 0.0, 0.0));
    s.hold(0, 20 * 16);
    let at = s.at();
    // against its wall, outside its parenting trigger; the lower ones as on the downhill side of a slope
    for (out, down) in [(1.8, 0.28), (1.7, 0.28), (1.8, 0.5), (1.7, 0.5)] {
        s.goes(Vec3::new(at.x - out, at.y - down, at.z - 0.75));
        lives(&mut s, 16);
        assert!(is_alive(s.h.sim.world(), s.player), "killed by a parked balloon {out} m out, {down} m down");
    }
    drop(s);
    let mut s = balloon(8.0, Vec3::new(0.0, 0.0, 0.0));
    s.h.sim.world_mut().get_mut::<Engine>(s.boat).unwrap().0.balloon.inflation = 1.0;
    lives(&mut s, 10 * 16);
    println!("measured sinking balloon at {:?}", s.at());
    assert!(!is_alive(s.h.sim.world(), s.player), "a balloon came down on a player who lives");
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
