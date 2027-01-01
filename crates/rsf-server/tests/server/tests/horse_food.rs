//! Food dropped before a standing horse (`RidableHorse.EatDroppedFood`).

use std::time::Duration;

use super::horse_hitch::APPLE;
use super::physx_horse::Rider;
use super::physx_player_boat::one_scene;
use crate::combat::hurt::Combat;
use crate::entity::world_item::{WorldItem, drop_moving};
use crate::math::Vec3;

/// A horse at `health`, and `n` apples dropped `ahead` metres before its origin.
fn fed(health: f32, ahead: f32, n: i32) -> Rider {
    let mut r = Rider::mounted();
    feed(&mut r, health, ahead, n);
    r
}

fn feed(r: &mut Rider, health: f32, ahead: f32, n: i32) {
    let (at, horse) = (r.at().position, r.horse);
    let w = r.h.sim.world_mut();
    w.get_mut::<Combat>(horse).unwrap().health = health;
    let item = crate::item_create::create(w, APPLE, n).unwrap();
    drop_moving(w, item, Vec3::new(at.x, at.y + 0.6, at.z + ahead), rsf_physics::v3(0.0, -1.0, 0.0)).unwrap();
}

/// How many apples lie anywhere `secs` later.
fn left(r: &mut Rider, secs: u32) -> i32 {
    (0..16 * secs).for_each(|_| drop(r.h.advance(Duration::from_micros(62_500))));
    let w = r.h.sim.world_mut();
    w.query::<&WorldItem>().iter(w).filter(|i| i.0.itemid == APPLE).map(|i| i.0.amount).sum()
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_hurt_horse_eats_what_is_dropped_before_it() {
    let _lock = one_scene();
    let mut r = fed(100.0, 1.4, 1);
    assert_eq!(left(&mut r, 3), 0, "one apple is gone after 1 to 2 s");
    assert_eq!(r.health(r.horse), 108.0);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_horse_left_alone_eats_what_is_dropped_before_it() {
    let _lock = one_scene();
    let mut r = Rider::mounted();
    let seat = crate::vehicle::seats_of(r.h.sim.world_mut(), r.horse)[0];
    let entity = crate::deployable::ctx::net_id(r.h.sim.world(), seat);
    r.h.send(1, super::metabolism_fixture::rpc(entity, crate::vehicle::mount::RPC_WANTS_DISMOUNT, vec![]));
    assert!(!r.rides());
    for asleep in [false, true] {
        feed(&mut r, 100.0, 1.4, 1);
        assert_eq!(left(&mut r, 8), 0, "asleep {asleep}");
    }
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_horse_eats_a_dropped_pile_meal_by_meal() {
    let _lock = one_scene();
    let mut r = fed(100.0, 1.4, 5);
    assert_eq!(left(&mut r, 3), 4);
    let later = left(&mut r, 20);
    assert!((0..=2).contains(&later), "one every 3 to 9 s: {later}");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_horse_leaves_food_behind_it() {
    let _lock = one_scene();
    assert_eq!(left(&mut fed(100.0, -4.0, 1), 4), 1);
}
