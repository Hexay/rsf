//! The delivery drone's errand: out to the shop, down to it, back and home (`deployable::market::drone`).

use bevy_ecs::prelude::*;

use super::marketplace::Shop;
use crate::base::flags::{self, RESERVED1, RESERVED2};
use crate::entity::Transform;
use crate::entity::saved::Restored;
use crate::math::Vec3;

/// `DeliveryDrone.State`
const TAKEOFF: i32 = 1;
pub(super) const FLY: i32 = 2;
const DESCEND: i32 = 3;
const PICK_UP: i32 = 4;
const ASCEND: i32 = 5;
pub(super) const RETURN: i32 = 6;
pub(super) const LANDING: i32 = 7;
/// One fixed step a frame.
pub(super) const FRAME: f32 = 0.0625;

pub(super) struct Errand {
    pub s: Shop,
    pub drone: Entity,
}

impl Errand {
    pub fn new() -> Self {
        Self::order(Shop::new(100))
    }

    fn order(mut s: Shop) -> Self {
        s.buy(1);
        let id = s.orders()[0];
        let drone = crate::farming::entity_of(s.w(), id).unwrap();
        Self { s, drone }
    }

    pub fn state(&mut self) -> Option<i32> {
        let d = self.drone;
        Some(self.s.w().get::<Restored>(d)?.0.delivery_drone.as_ref()?.state)
    }

    pub fn at(&mut self, e: Entity) -> Vec3 {
        self.s.w().get::<Transform>(e).unwrap().position
    }

    /// Frames until the drone is in `state` (`None`: gone), at most `seconds`; every state it passed and where it entered it.
    pub fn until(&mut self, state: Option<i32>, seconds: f32) -> Vec<(i32, Vec3)> {
        let mut seen: Vec<(i32, Vec3)> = Vec::new();
        let mut left = seconds;
        while self.state() != state {
            assert!(left > 0.0, "still {:?} after {seen:?}", self.state());
            self.s.f.wait(FRAME);
            left -= FRAME;
            let d = self.drone;
            if let Some(now) = self.state().filter(|&n| seen.last().is_none_or(|l| l.0 != n)) {
                let p = self.at(d);
                seen.push((now, p));
            }
        }
        seen
    }
}

#[test]
fn a_tower_in_the_way_is_flown_over() {
    let mut e = Errand::new();
    let (pad, top) = (e.at(e.drone), 90.0);
    let tower = ([pad.x + 50.0, top / 2.0, pad.z], [12.0, top, 40.0]);
    let mut physics = super::ballista_fixture::ground(pad, -100.0, &[tower]);
    physics.library = e.s.w().resource::<crate::physics::Physics>().library.clone();
    e.s.w().insert_resource(physics);
    let drone = e.drone;
    let mut crossed = 0;
    for _ in 0..2400 {
        if e.state() == Some(PICK_UP) {
            break;
        }
        let at = e.at(drone);
        if (at.x - tower.0[0]).abs() < 6.0 {
            crossed += 1;
            assert!(at.y > top, "through the tower at {at:?}");
        }
        e.s.f.wait(FRAME);
    }
    assert_eq!(e.state(), Some(PICK_UP));
    assert!(crossed > 0);
}

#[test]
fn the_customer_sees_the_drone_rise() {
    let mut s = Shop::new(100);
    // the boot of a live server: vanilla's invoke handlers exist, though its clock runs free
    crate::determinism::start::install_free(s.w());
    let mut e = Errand::order(s);
    let drone = e.drone;
    let id = super::car_lift_car::id(e.s.w(), drone);
    let mut sent = Vec::new();
    for _ in 0..64 {
        let cmds = e.s.f.wait(FRAME / 2.0);
        sent.extend(super::harness::packets(&cmds, 1).into_iter().filter_map(|p| match p {
            rsf_net::Packet::EntityPosition(m) if m.id == id => Some(m.position.y),
            _ => None,
        }));
    }
    assert!((28..=33).contains(&sent.len()), "one a fixed step over 2 s: {sent:?}");
    assert_eq!(sent.last().copied(), Some(e.at(drone).y));
}

#[test]
fn the_drone_flies_to_the_shop_and_home_through_every_state() {
    let mut e = Errand::new();
    let (drone, machine) = (e.drone, e.s.machine);
    let pad = e.at(drone);
    let out = e.until(Some(PICK_UP), 120.0);
    assert_eq!(out.iter().map(|s| s.0).collect::<Vec<_>>(), [TAKEOFF, FLY, DESCEND, PICK_UP]);
    assert!((out[1].1.y - pad.y - 15.0).abs() < 1.0, "15 m over the pad: {:?}", out[1].1);
    let shop = e.at(machine);
    let front = Vec3::new(shop.x, shop.y + 1.0, shop.z + 1.0);
    let there = out[3].1;
    assert!((there.x - front.x).abs() < 0.6 && (there.y - front.y).abs() < 0.6 && (there.z - front.z).abs() < 0.6, "{there:?} for {front:?}");
    assert!(!flags::has(e.s.w(), drone, RESERVED1), "nothing on board yet");
    assert!(flags::has(e.s.w(), drone, RESERVED2), "its motors run");

    let back = e.until(Some(LANDING), 120.0);
    assert_eq!(back.iter().map(|s| s.0).collect::<Vec<_>>(), [PICK_UP, ASCEND, RETURN, LANDING]);
    assert!(flags::has(e.s.w(), drone, RESERVED1), "it carries the goods");
    assert_eq!(e.s.orders().len(), 1, "not landed yet");
}
